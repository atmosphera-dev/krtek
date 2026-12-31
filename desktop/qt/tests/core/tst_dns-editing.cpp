// SPDX-License-Identifier: GPL-3.0-or-later
// The servers of "Use custom DNS server".
#include "settings/dns-editing.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::settings;

namespace {

// The settings that the service has. A change arrives there when `save()` is called.
struct Editing : DnsEditing {
    explicit Editing(const DnsOptions &options) : stored(options) {
        setOptions(options);
        connect(this, &DnsEditing::changeRequested, this,
                [this](const DnsChange &change) { changes << change; });
        connect(this, &DnsEditing::saveRequested, this,
                [this](int number, const DnsChange &change) {
                    changes << change;
                    saves << number;
                });
    }

    void save(bool worked = true) {
        QCOMPARE(changes.size(), 1);
        finishNext(worked);
    }

    // The changes are made in their order.
    void finishNext(bool worked = true) {
        const auto change = changes.takeFirst();
        // Also when the service refuses it then.
        const auto after = change.make(stored);
        if (worked) {
            if (change.accepted)
                change.accepted(stored, after);
            stored = after;
        }
        if (!saves.isEmpty())
            onSaved(saves.takeFirst(), worked);
    }

    DnsOptions stored;
    QList<DnsChange> changes;
    QList<int> saves;
};

const DnsOptions two{.state = DnsState::Custom, .addresses = {u"9.9.9.9"_s, u"1.1.1.1"_s}};

} // namespace

class DnsEditingTest : public QObject {
    Q_OBJECT

private slots:
    void opensOnlyAFieldWithoutAddresses() {
        Editing dns{DnsOptions()};
        QVERIFY(dns.isAvailable() && !dns.isOn() && !dns.isOpen());
        dns.setOn(true);
        QVERIFY(dns.isOn() && dns.isOpen() && dns.isAdding());
        QVERIFY(dns.changes.isEmpty());
        dns.setOn(false);
        QVERIFY(!dns.isOn() && !dns.isAdding());
        QVERIFY(dns.changes.isEmpty());
    }

    void staysOpenUntilTheFirstAddressIsThere() {
        Editing dns{DnsOptions()};
        dns.setOn(true);
        dns.submit(u"9.9.9.9"_s);
        // Enter again changes nothing, and the field stays until it is saved.
        dns.submit(u"9.9.9.9"_s);
        dns.leave();
        QVERIFY(dns.isAdding());
        dns.save();
        QVERIFY(!dns.isAdding() && dns.isOpen());
        QCOMPARE(dns.stored.state, DnsState::Custom);
        dns.setOptions(dns.stored);
        QVERIFY(dns.isOn() && dns.isOpen());

        // The settings can also be here before the answer.
        Editing early{DnsOptions()};
        early.setOn(true);
        early.submit(u"9.9.9.9"_s);
        early.setOptions({.state = DnsState::Custom, .addresses = {u"9.9.9.9"_s}});
        early.save();
        early.setOptions({.addresses = {u"9.9.9.9"_s}});
        QVERIFY(!early.isOpen());
    }

    void closesWhenSavingFails() {
        Editing dns{DnsOptions()};
        dns.setOn(true);
        dns.submit(u"9.9.9.9"_s);
        dns.save(false);
        QVERIFY(!dns.isOn() && !dns.isOpen());
    }

    void marksWhatItCanNotTake() {
        Editing dns{two};
        dns.add();
        for (const auto &text : {u"nonsense"_s, u"9.9.9.9"_s, u""_s}) {
            dns.submit(text);
            QVERIFY(dns.isInvalid() && dns.isAdding());
            dns.onTyped();
            QVERIFY(!dns.isInvalid());
        }
        dns.edit(1);
        dns.submit(u"9.9.9.9"_s);
        QVERIFY(dns.isInvalid() && dns.rows().at(1).isInvalid && !dns.rows().at(0).isInvalid);
        QVERIFY(dns.changes.isEmpty());
        dns.leave();
        QVERIFY(!dns.isInvalid() && !dns.rows().at(1).isEdited);
    }

    void asksAboutPrivateAddresses() {
        Editing dns{two};
        dns.add();
        dns.submit(u"192.168.1.1"_s);
        QVERIFY(dns.asks() && dns.changes.isEmpty());
        // The dialog takes the focus.
        dns.leave();
        QVERIFY(dns.isAdding());
        dns.refuse();
        QVERIFY(!dns.asks() && dns.isAdding());
        dns.submit(u"192.168.1.1"_s);
        dns.confirm();
        QVERIFY(!dns.asks());
        dns.save();
        QCOMPARE(dns.stored.addresses.last(), u"192.168.1.1"_s);

        dns.setOptions(dns.stored);
        dns.edit(0);
        dns.submit(u"10.0.0.1"_s);
        QVERIFY(dns.asks());
        dns.confirm();
        dns.save();
        QCOMPARE(dns.stored.addresses,
                 (QStringList{u"10.0.0.1"_s, u"1.1.1.1"_s, u"192.168.1.1"_s}));
    }

    void changesAndRemovesAddresses() {
        Editing dns{two};
        dns.edit(1);
        dns.submit(u"1.1.1.1"_s);
        QVERIFY(!dns.rows().at(1).isEdited && dns.changes.isEmpty());
        dns.edit(1);
        dns.submit(u"8.8.8.8"_s);
        dns.save();
        QVERIFY(!dns.rows().at(1).isEdited);
        QCOMPARE(dns.stored.addresses, (QStringList{u"9.9.9.9"_s, u"8.8.8.8"_s}));
        dns.setOptions(dns.stored);
        dns.remove(0);
        dns.save();
        QCOMPARE(dns.stored.state, DnsState::Custom);
        dns.setOptions(dns.stored);
        dns.remove(0);
        dns.save();
        QCOMPARE(dns.stored, DnsOptions());
    }

    void aRemovalDoesNotCloseTheField() {
        Editing dns{two};
        dns.remove(0);
        dns.add();
        dns.submit(u"8.8.8.8"_s);
        dns.stored = dns.changes.takeFirst().make(dns.stored);
        dns.setOptions(dns.stored);
        QVERIFY(dns.isAdding());
        dns.save(false);
        QVERIFY(!dns.isAdding());
        QCOMPARE(dns.stored.addresses, QStringList{u"1.1.1.1"_s});
    }

    void anOlderSaveDoesNotCloseTheField() {
        Editing dns{two};
        dns.edit(0);
        dns.submit(u"8.8.8.8"_s);
        dns.edit(1);
        dns.submit(u"8.8.4.4"_s);
        QCOMPARE(dns.changes.size(), 2);
        dns.finishNext();
        dns.setOptions(dns.stored);
        QVERIFY(dns.rows().at(1).isEdited);
        dns.finishNext();
        QVERIFY(!dns.rows().at(1).isEdited);
        QCOMPARE(dns.stored.addresses, (QStringList{u"8.8.8.8"_s, u"8.8.4.4"_s}));
    }

    void turnsOffWhileTheFirstAddressIsSaved() {
        for (const bool isAnswered : {false, true}) {
            Editing dns{DnsOptions()};
            dns.setOn(true);
            dns.submit(u"9.9.9.9"_s);
            if (isAnswered)
                dns.finishNext();
            dns.setOn(false);
            QVERIFY(!dns.isOn() && !dns.isOpen());
            while (!dns.changes.isEmpty())
                dns.finishNext();
            QCOMPARE(dns.stored, (DnsOptions{.addresses = {u"9.9.9.9"_s}}));
            dns.setOptions(dns.stored);
            QVERIFY(!dns.isOn() && !dns.isOpen());
        }
    }

    void turnsOffAndOnWhileTheFirstAddressIsSaved() {
        for (const bool isAnswered : {false, true}) {
            Editing dns{DnsOptions()};
            dns.setOn(true);
            dns.submit(u"9.9.9.9"_s);
            if (isAnswered)
                dns.finishNext();
            dns.setOn(false);
            dns.setOn(true);
            QVERIFY(!dns.isAdding());
            while (!dns.changes.isEmpty())
                dns.finishNext();
            QCOMPARE(dns.stored,
                     (DnsOptions{.state = DnsState::Custom, .addresses = {u"9.9.9.9"_s}}));
            dns.setOptions(dns.stored);
            QVERIFY(dns.isOn());
        }
        // Without an address there is something to type again.
        Editing dns{DnsOptions()};
        dns.setOn(true);
        dns.submit(u"9.9.9.9"_s);
        dns.save(false);
        dns.setOn(true);
        QVERIFY(dns.isAdding());
    }

    void changesARowAgainThatIsStillSaved() {
        for (const bool firstWorks : {true, false}) {
            Editing dns{two};
            dns.edit(0);
            dns.submit(u"8.8.8.8"_s);
            dns.edit(1);
            // The page still shows the old address.
            dns.edit(0);
            dns.submit(u"8.8.4.4"_s);
            dns.edit(1);
            dns.remove(0);
            QCOMPARE(dns.changes.size(), 3);
            dns.finishNext(firstWorks);
            dns.finishNext();
            QCOMPARE(dns.stored.addresses, (QStringList{u"8.8.4.4"_s, u"1.1.1.1"_s}));
            dns.finishNext();
            QCOMPARE(dns.stored.addresses, QStringList{u"1.1.1.1"_s});
        }
    }

    // Two rows get the same new address before the page has heard of the first one.
    void removesNoOtherAddressAfterAChangeThatDidNothing() {
        Editing dns{two};
        dns.edit(0);
        dns.submit(u"8.8.8.8"_s);
        dns.edit(1);
        dns.submit(u"8.8.8.8"_s);
        dns.remove(1);
        dns.remove(1);
        while (!dns.changes.isEmpty())
            dns.finishNext();
        QCOMPARE(dns.stored.addresses, QStringList{u"8.8.8.8"_s});
    }

    // The page still shows the row that is gone.
    void removesNoOtherAddressInTheSecondTry() {
        Editing changed{two};
        changed.edit(0);
        changed.submit(u"8.8.8.8"_s);
        changed.remove(0);
        changed.edit(1);
        changed.submit(u"8.8.8.8"_s);
        changed.remove(0);
        while (!changed.changes.isEmpty())
            changed.finishNext();
        QCOMPARE(changed.stored.addresses, QStringList{u"8.8.8.8"_s});

        // An address that another row had before.
        Editing added{two};
        const auto save = [&added] {
            added.save();
            added.setOptions(added.stored);
        };
        added.edit(0);
        added.submit(u"8.8.8.8"_s);
        save();
        added.add();
        added.submit(u"9.9.9.9"_s);
        save();
        QCOMPARE(added.stored.addresses, (QStringList{u"8.8.8.8"_s, u"1.1.1.1"_s, u"9.9.9.9"_s}));
        added.remove(2);
        added.remove(2);
        while (!added.changes.isEmpty())
            added.finishNext();
        QCOMPARE(added.stored.addresses, (QStringList{u"8.8.8.8"_s, u"1.1.1.1"_s}));
    }

    void removesARowInTheSecondTryWhenTheFirstFails() {
        Editing dns{two};
        dns.edit(0);
        dns.submit(u"8.8.8.8"_s);
        dns.finishNext();
        // The page still shows the old address.
        dns.remove(0);
        dns.finishNext(false);
        QCOMPARE(dns.stored.addresses, (QStringList{u"8.8.8.8"_s, u"1.1.1.1"_s}));
        dns.remove(0);
        dns.finishNext();
        QCOMPARE(dns.stored.addresses, QStringList{u"1.1.1.1"_s});
    }

    // The events of the changes before it come while it is on its way.
    void turnsOffWhileAnAddressIsSavedInAListThatWasEmptied() {
        const DnsOptions one{.state = DnsState::Custom, .addresses = {u"9.9.9.9"_s}};
        for (const QString &address : {u"8.8.8.8"_s, u"2001:DB8::1"_s}) {
            Editing dns{one};
            dns.remove(0);
            dns.add();
            dns.submit(address);
            dns.setOptions(one);
            dns.finishNext();
            dns.setOptions(dns.stored);
            QVERIFY(dns.stored.addresses.isEmpty());
            dns.setOn(false);
            while (!dns.changes.isEmpty())
                dns.finishNext();
            QCOMPARE(dns.stored, (DnsOptions{.addresses = {address}}));
            // Once it is there, nothing is on its way.
            dns.stored.addresses = {address.toLower()};
            dns.setOptions(dns.stored);
            dns.setOptions({});
            dns.setOn(true);
            QVERIFY(dns.isAdding());
        }
    }

    void followsOnlyWhatHasChanged() {
        ReplacedAddresses replaced;
        replaced.follow({u"a"_s, u"x"_s}, {u"b"_s, u"x"_s});
        replaced.follow({u"b"_s, u"x"_s}, {u"b"_s, u"x"_s});
        QCOMPARE(replaced.currentOf(u"a"_s, {u"b"_s}), u"b"_s);
        replaced.follow({u"b"_s, u"x"_s}, {u"x"_s});
        QCOMPARE(replaced.currentOf(u"a"_s, {u"b"_s}), u"a"_s);
        replaced.follow({u"a"_s}, {u"b"_s});
        // Another row gets it.
        replaced.follow({u"x"_s}, {u"x"_s, u"b"_s});
        QCOMPARE(replaced.currentOf(u"a"_s, {u"b"_s}), u"a"_s);
    }

    void followsAnAddressToTheNewestOne() {
        ReplacedAddresses replaced;
        replaced.add(u"a"_s, u"b"_s);
        replaced.add(u"b"_s, u"c"_s);
        QCOMPARE(replaced.currentOf(u"a"_s, {u"c"_s}), u"c"_s);
        QCOMPARE(replaced.currentOf(u"a"_s, {u"a"_s, u"c"_s}), u"a"_s);
        QCOMPARE(replaced.currentOf(u"x"_s, {u"c"_s}), u"x"_s);
        // Back to the first one, which must not go round for ever.
        replaced.add(u"c"_s, u"a"_s);
        replaced.add(u"a"_s, u"a"_s);
        QCOMPARE(replaced.currentOf(u"b"_s, {u"a"_s}), u"a"_s);
        QCOMPARE(replaced.currentOf(u"b"_s, {}), u"a"_s);
    }

    void followsNoAddressToAnotherRow() {
        ReplacedAddresses replaced;
        replaced.add(u"a"_s, u"b"_s);
        replaced.add(u"b"_s, u"c"_s);
        // Another row gets the one in the middle.
        replaced.add(u"x"_s, u"b"_s);
        const QStringList stored{u"c"_s, u"b"_s};
        QCOMPARE(replaced.currentOf(u"a"_s, stored), u"c"_s);
        QCOMPARE(replaced.currentOf(u"x"_s, stored), u"b"_s);
        replaced.forget(u"c"_s);
        QCOMPARE(replaced.currentOf(u"a"_s, {u"c"_s}), u"a"_s);
    }

    void savesAddressesAsTheServiceReadsThem() {
        Editing dns{two};
        dns.add();
        dns.submit(u"001.1.01.1"_s);
        QVERIFY(dns.isInvalid()); // the same as 1.1.1.1
        dns.submit(u"008.008.4.000"_s);
        dns.save();
        QCOMPARE(dns.stored.addresses.last(), u"8.8.4.0"_s);
    }

    void turnsOffAndOnWithAddresses() {
        Editing dns{two};
        dns.setOn(false);
        dns.save();
        QCOMPARE(dns.stored.state, DnsState::Default);
        QCOMPARE(dns.stored.addresses, two.addresses);
        dns.setOptions(dns.stored);
        QVERIFY(!dns.isOpen());
        dns.setOn(true);
        QVERIFY(!dns.isAdding());
        dns.save();
        QCOMPARE(dns.stored, two);
    }

    void closesAFieldWhoseAddressIsGone() {
        Editing dns{two};
        dns.edit(1);
        dns.setOptions({.state = DnsState::Custom,
                        .addresses = {u"9.9.9.9"_s, u"1.1.1.1"_s},
                        .blockAds = true});
        QVERIFY(dns.rows().at(1).isEdited);
        dns.setOptions({.state = DnsState::Custom, .addresses = {u"1.1.1.1"_s}});
        QVERIFY(!dns.rows().first().isEdited);
    }

    void isNotThereWithABlocker() {
        DnsOptions options;
        for (const auto blocker :
             {Blocker::Ads, Blocker::Trackers, Blocker::Malware, Blocker::Gambling,
              Blocker::AdultContent, Blocker::SocialMedia}) {
            const auto blocking = withBlocker(options, blocker, true);
            QVERIFY(isBlocking(blocking, blocker) && isBlockingAny(blocking));
            QVERIFY(!Editing(blocking).isAvailable());
            QCOMPARE(withBlocker(blocking, blocker, false), options);
        }
        // Both can be stored together, by the command line.
        QVERIFY(Editing(withBlocker(two, Blocker::Ads, true)).isAvailable());
    }

    void changesOnlyWhatIsStillThere() {
        const DnsOptions unknown{
            .state = DnsState::Unknown, .unknownState = 7, .addresses = {u"1.1.1.1"_s}};
        QCOMPARE(withOtherAddress(two, u"8.8.8.8"_s, u"7.7.7.7"_s), two);
        QCOMPARE(withAddress(two, u"9.9.9.9"_s), two);
        QCOMPARE(withoutAddress(unknown, u"1.1.1.1"_s).state, DnsState::Unknown);
        QCOMPARE(withCustomDns({}, true), DnsOptions());
        QCOMPARE(withCustomDns(unknown, true).state, DnsState::Custom);
    }
};

QTEST_GUILESS_MAIN(DnsEditingTest)
#include "tst_dns-editing.moc"
