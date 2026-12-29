// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/private-networks/split-dns.spec.ts, "Rule note" of krtek/shared-pieces.spec.ts, and
// the names that the service and Android check too.
#include "network-fixtures.h"
#include "private-networks/domain-name.h"
#include "private-networks/split-dns-draft.h"

#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::networks;
using namespace krtek::networks::fixtures;

namespace {

const LocalRule rule = localRule();
const Tunnel tunnel = wireGuardTunnel();
const DnsTunnel viaTunnel = dnsTunnel(tunnel);
const SplitDns stored{
    .enabled = true, .suffixes = {u"home."_s}, .resolver = u"192.168.1.1"_s, .localRuleId = ruleId};
const SplitDnsDraft opened = splitDnsDraft(stored);

std::optional<SplitDns> save(const SplitDnsDraft &draft, const Policy &policy) {
    const auto changed = withSplitDns(policy, draft, policy);
    return changed ? std::optional(changed->splitDns) : std::nullopt;
}

} // namespace

class SplitDnsTest : public QObject {
    Q_OBJECT

private slots:
    void agreesWithTheServiceAndAndroidAboutNames() {
        QFile file(QStringLiteral(SPLIT_DNS_NAMES));
        QVERIFY(file.open(QIODevice::ReadOnly));
        const auto names = QJsonDocument::fromJson(file.readAll()).object();
        const auto accepted = names["accepted"_L1].toArray();
        const auto rejected = names["rejected"_L1].toArray();
        QVERIFY(!accepted.isEmpty() && !rejected.isEmpty());
        for (const auto &name : accepted) {
            const QString input = name["input"_L1].toString();
            QVERIFY2(normalizeDomain(input) == name["canonical"_L1].toString(), qPrintable(input));
        }
        for (const auto &name : rejected)
            QVERIFY2(!normalizeDomain(name.toString()), qPrintable(name.toString()));
        for (const auto &group : names["matching"_L1].toArray()) {
            const auto canonical = group["canonical"_L1].toArray().toVariantList();
            for (const auto &entry : group["entries"_L1].toArray())
                QVERIFY(canonical.contains(normalizeDomain(entry.toString()).value_or(QString())));
        }
    }

    void doesNotReadANameAsAnythingElse() {
        for (const QString &input :
             {u"home?a"_s, u"home#a"_s, u"a%2eb"_s, u"a b"_s, u"a\tb"_s, u"127.1"_s, u"0x7f.1"_s,
              u"home.1"_s, u"1"_s, u"\uff11.\uff12"_s, u"a"_s + QChar(0xd800)})
            QVERIFY2(!normalizeDomain(input), qPrintable(input));
        const QString longest(63, u'a');
        QVERIFY(!normalizeDomain(longest + u'a'));
        QVERIFY(normalizeDomain(longest + u".home"_s));
        QVERIFY(!normalizeDomain(QStringList(128, u"a"_s).join(u'.')));
        QCOMPARE(normalizeDomain(u"home\u3002arpa"_s), u"home.arpa."_s);
    }

    void hidesTheFinalDotOnlyOfAValidName() {
        QCOMPARE(domainText(u"home."_s), u"home"_s);
        QCOMPARE(domainText(u"HOME."_s), u"HOME."_s);
        QCOMPARE(domainText(u"https://home."_s), u"https://home."_s);
        QCOMPARE(normalizeDomainName(u" Nas.Home. "_s), u"nas.home"_s);
        QVERIFY(!normalizeDomainName(u" .home"_s));
    }

    void checksThatTheTunnelCanReachTheServer() {
        DnsTunnel wide{.addresses = {u"10.0.0.2/32"_s},
                       .allowedIps = {u"0.0.0.0/0"_s, u"fd00::/64"_s}};
        QVERIFY(canReachThrough(wide, u"10.0.0.1"_s));
        for (const QString &server :
             {u"0.0.0.0"_s, u"127.0.0.1"_s, u"224.0.0.1"_s, u"255.255.255.255"_s, u"fd00::53"_s,
              u"10.0.0.2"_s, u"router.home"_s})
            QVERIFY2(!canReachThrough(wide, server), qPrintable(server));
        wide.addresses << u"fd00::2/128"_s;
        wide.allowedIps << u"::/0"_s;
        QVERIFY(canReachThrough(wide, u"fd00::53"_s));
        for (const QString &server : {u"::"_s, u"::1"_s, u"ff02::1"_s})
            QVERIFY2(!canReachThrough(wide, server), qPrintable(server));
        wide.allowedIps = {u"192.168.1.0/24"_s};
        QVERIFY(!canReachThrough(wide, u"10.0.0.1"_s));
    }

    void neverGuessesFromOldSettingsWithTwoAssociations() {
        const auto both =
            with(stored, [](auto &splitDns) { splitDns.tunnel = SplitDns::Tunnel{tunnelId}; });
        QVERIFY(!effectivePath(both));
        QCOMPARE(splitDnsFault(both, {rule}, {tunnel}), SplitDnsFault::ConflictingPaths);
        QCOMPARE(effectivePath(
                     with(both, [](auto &splitDns) { splitDns.path = SplitDnsPath::Automatic; })),
                 SplitDnsPath::Automatic);
        QCOMPARE(effectivePath(with(both, [](auto &splitDns) { splitDns.localRuleId.reset(); })),
                 SplitDnsPath::Tunnel);
        QCOMPARE(effectivePath(stored), SplitDnsPath::Local);
    }

    void requiresEverythingOnlyWhenItIsOn() {
        const auto fault = [](const auto &edit) {
            return splitDnsFault(with(stored, edit), {rule}, {tunnel});
        };
        QVERIFY(!fault([](auto &) {}));
        QCOMPARE(fault([](auto &dns) { dns.suffixes.clear(); }), SplitDnsFault::MissingDomain);
        QVERIFY(!fault([](auto &dns) {
            dns.suffixes.clear();
            dns.enabled = false;
        }));
        QCOMPARE(fault([](auto &dns) {
                     dns.suffixes = {u"*.home"_s};
                     dns.enabled = false;
                 }),
                 SplitDnsFault::InvalidDomain);
        QCOMPARE(fault([](auto &dns) { dns.resolver.reset(); }), SplitDnsFault::MissingResolver);
        QCOMPARE(fault([](auto &dns) { dns.localRuleId.reset(); }),
                 SplitDnsFault::MissingAssociation);
        QCOMPARE(fault([](auto &dns) { dns.localRuleId = otherRuleId; }),
                 SplitDnsFault::UnknownAssociation);
        QCOMPARE(fault([](auto &dns) { dns.resolver = u"10.0.0.1"_s; }),
                 SplitDnsFault::ResolverNotCovered);
        const auto throughTunnel = [&fault](const std::optional<QString> &id,
                                            const QString &resolver = u"192.168.1.1"_s) {
            return fault([&](auto &dns) {
                dns.localRuleId.reset();
                dns.tunnel = SplitDns::Tunnel{id};
                dns.resolver = resolver;
            });
        };
        QVERIFY(!throughTunnel(tunnelId));
        QCOMPARE(throughTunnel({}), SplitDnsFault::MissingAssociation);
        QCOMPARE(throughTunnel(ruleId), SplitDnsFault::UnknownAssociation);
        QCOMPARE(throughTunnel(tunnelId, u"10.0.0.2"_s), SplitDnsFault::TunnelCannotReachResolver);
    }

    void givesBackTheSettingsThatItWasOpenedWith() {
        QCOMPARE(opened.domains, QStringList{u"home"_s});
        QCOMPARE(save(opened, policyWith({rule})), stored);
        QCOMPARE(save(splitDnsDraft({}), policyWith({})), SplitDns());
        const SplitDns noProfile{.tunnel = SplitDns::Tunnel()};
        QCOMPARE(splitDnsDraft(noProfile).path, SplitDnsPath::Tunnel);
        QCOMPARE(save(splitDnsDraft(noProfile), policyWith({})), noProfile);
    }

    void keepsInvalidStoredTextForRepair() {
        const QString invalid = u"  https://wrong.example/  "_s;
        const auto draft =
            splitDnsDraft(with(stored, [&](auto &splitDns) { splitDns.suffixes = {invalid}; }));
        QCOMPARE(draft.domains, QStringList{invalid});
        QCOMPARE(splitDnsProblem(draft, {rule}, {}), EditorProblem::InvalidDomain);
        QVERIFY(!save(draft, policyWith({rule})));
    }

    void findsNamesThatAreTheSameDomain() {
        const auto repeated = with(opened, [](auto &draft) {
            draft.domains = {u"HOME."_s, u".home"_s, u"nas.home"_s, QString()};
        });
        QCOMPARE(splitDnsProblem(repeated, {rule}, {}), EditorProblem::DuplicateDomain);
        QCOMPARE(domainProblem(repeated, u"HOME."_s), EditorProblem::DuplicateDomain);
        QCOMPARE(domainProblem(repeated, u".home"_s), EditorProblem::DuplicateDomain);
        QCOMPARE(domainProblem(repeated, u"nas.home"_s), MaybeProblem());
        QCOMPARE(domainProblem(repeated, QString()), MaybeProblem());
        const auto distinct = with(repeated, [](auto &draft) { draft.domains.removeFirst(); });
        QCOMPARE(save(distinct, policyWith({rule}))->suffixes,
                 (QStringList{u"home."_s, u"nas.home."_s}));
    }

    void namesTheFirstFieldToCorrect() {
        const auto problem = [](const auto &edit) {
            return splitDnsProblem(with(opened, edit), {rule}, viaTunnel);
        };
        QCOMPARE(problem([](auto &) {}), MaybeProblem());
        QCOMPARE(problem([](auto &draft) { draft.domains.clear(); }), EditorProblem::MissingDomain);
        QCOMPARE(problem([](auto &draft) { draft.resolver.clear(); }),
                 EditorProblem::InvalidResolver);
        QCOMPARE(problem([](auto &draft) { draft.resolver = u"router.home"_s; }),
                 EditorProblem::InvalidResolver);
        QCOMPARE(problem([](auto &draft) { draft.localRuleId.reset(); }),
                 EditorProblem::MissingLocalRule);
        QCOMPARE(problem([](auto &draft) { draft.localRuleId = otherRuleId; }),
                 EditorProblem::ResolverNotCovered);
        QCOMPARE(problem([](auto &draft) { draft.resolver = u"172.16.0.1"_s; }),
                 EditorProblem::ResolverNotCovered);
        QCOMPARE(resolverProblem(withResolver(opened, QString()), {}), MaybeProblem());
        QCOMPARE(resolverProblem(withResolver(opened, u"x"_s), {}), EditorProblem::InvalidResolver);
    }

    void replacesNothingButSplitDns() {
        const auto off = with(localRule(), [](auto &rule) {
            rule.id = otherRuleId;
            rule.enabled = false;
        });
        const auto current = with(policyWith({off, rule}), [](auto &policy) {
            policy.skipLocalRulesForExcludedApps = false;
        });
        QCOMPARE(withSplitDns(current, opened, current),
                 with(current, [](auto &policy) { policy.splitDns = stored; }));
        // A copy of a rule is refused, unless it is stored already.
        QVERIFY(!withSplitDns(policyWith({rule, rule}), opened, policyWith({rule})));
        QVERIFY(withSplitDns(policyWith({rule, rule}), opened, policyWith({rule, rule})));
    }

    void needsTheTunnelThatWasChosen() {
        const auto draft = withPath(opened, SplitDnsPath::Tunnel, viaTunnel, false);
        QCOMPARE(save(draft, policyWith({}, {tunnel})), with(stored, [](auto &splitDns) {
                     splitDns.localRuleId.reset();
                     splitDns.tunnel = SplitDns::Tunnel{tunnelId};
                 }));
        QCOMPARE(splitDnsProblem(draft, {}, {}), EditorProblem::MissingTunnel);
        QVERIFY(needsPathSelection(draft, {}));
        QVERIFY(!needsPathSelection(draft, viaTunnel));
        const auto elsewhere = withResolver(draft, u"172.16.0.1"_s);
        QCOMPARE(splitDnsProblem(elsewhere, {}, viaTunnel),
                 EditorProblem::TunnelCannotReachResolver);
        QCOMPARE(resolverProblem(elsewhere, viaTunnel), EditorProblem::TunnelCannotReachResolver);
    }

    void keepsContradictingSettingsUntilTheUserChooses() {
        const auto both =
            with(stored, [](auto &splitDns) { splitDns.tunnel = SplitDns::Tunnel{tunnelId}; });
        const auto current = policyWith({rule}, {tunnel}, both);
        const auto draft = splitDnsDraft(both);
        QCOMPARE(draft.path, SplitDnsPath::Tunnel);
        QCOMPARE(draft.tunnelId, tunnelId);
        QCOMPARE(draft.localRuleId, ruleId);
        QCOMPARE(splitDnsProblem(draft, {rule}, viaTunnel), EditorProblem::ConflictingPaths);
        QVERIFY(!save(draft, current));
        QCOMPARE(save(withPath(draft, SplitDnsPath::Local, viaTunnel, false), current), stored);
        const auto stray =
            splitDnsDraft(with(both, [](auto &dns) { dns.path = SplitDnsPath::Local; }));
        QCOMPARE(splitDnsProblem(stray, {rule}, viaTunnel), EditorProblem::ConflictingPaths);
    }

    void startsWithAServerThatBothPathsCanReach() {
        const auto home = dnsTunnel(with(wireGuardTunnel(), [](auto &tunnel) {
            tunnel.allowedIps = {u"0.0.0.0/0"_s};
            tunnel.dnsServers = {u"router.home"_s, u"10.0.0.2"_s, u"10.0.0.1"_s, u"192.168.1.1"_s};
        }));
        QVERIFY(!initialSplitDnsDraft(policyWith({}), {}).enabled);
        const auto local = initialSplitDnsDraft(policyWith({rule}), {});
        QCOMPARE(local.path, SplitDnsPath::Local);
        QCOMPARE(local.localRuleId, ruleId);
        QVERIFY(!local.importedResolver);
        const auto through = initialSplitDnsDraft(policyWith({}), home);
        QCOMPARE(through.path, SplitDnsPath::Tunnel);
        QCOMPARE(through.resolver, u"10.0.0.1"_s);
        QVERIFY(through.importedResolver);
        const auto both = initialSplitDnsDraft(policyWith({rule}), home);
        QCOMPARE(both.path, SplitDnsPath::Automatic);
        QCOMPARE(both.resolver, u"192.168.1.1"_s);
        QCOMPARE(both.domains, QStringList());
        QCOMPARE(selectedLocalRuleId(both, {rule}), ruleId);
    }

    void offersOnlyPathsThatExist() {
        using enum SplitDnsPath;
        QCOMPARE(splitDnsPaths(false, false), QList<SplitDnsPath>());
        QCOMPARE(splitDnsPaths(true, true), (QList{Automatic, Tunnel, Local}));
        QCOMPARE(splitDnsPaths(true, true, true), (QList{Automatic, Tunnel}));
    }

    void letsTheUserChooseBetweenRulesThatBothFit() {
        const QList rules{rule, with(rule, [](auto &rule) { rule.id = otherRuleId; })};
        QCOMPARE(rulesForResolver(rules, {}), QList<LocalRule>());
        QCOMPARE(rulesForResolver(rules, u"192.168.1.1"_s), rules);
        const auto initial =
            withResolver(initialSplitDnsDraft(policyWith(rules), {}), u"192.168.1.1"_s);
        QVERIFY(!selectedLocalRuleId(initial, rules));
        // A chosen rule isn't replaced behind the user's back, even when it is gone.
        QCOMPARE(selectedLocalRuleId(withLocalRule(initial, otherRuleId), {rule}), otherRuleId);
    }

    void noticesChangesButNotEmptyFields() {
        const auto isSame = [](const auto &edit) {
            return sameSplitDnsDraft(opened, with(opened, edit));
        };
        QVERIFY(isSame([](auto &) {}));
        QVERIFY(isSame([](auto &draft) { draft.domains << QString(); }));
        QVERIFY(isSame([](auto &draft) { draft.importedResolver = true; }));
        QVERIFY(!isSame([](auto &draft) { draft.enabled = false; }));
        QVERIFY(!isSame([](auto &draft) { draft.localRuleId.reset(); }));
    }

    void isCompleteBeforeItIsSavedWithAnImport() {
        const auto preview = importPreview();
        const auto initial = initialSplitDnsDraft(policyWith({}), dnsTunnel(preview));
        QVERIFY(!splitDnsForImport(initial, {}, preview));
        const auto complete = with(initial, [](auto &draft) { draft.domains = {u"home"_s}; });
        QCOMPARE(splitDnsForImport(complete, {}, preview),
                 (SplitDns{.enabled = true,
                           .suffixes = {u"home."_s},
                           .resolver = u"10.8.0.1"_s,
                           .tunnel = SplitDns::Tunnel(),
                           .path = SplitDnsPath::Tunnel}));
    }

    void explainsTheLocalRule() {
        using enum LocalRuleNote;
        QCOMPARE(localRuleNote(opened, {rule}), None);
        QCOMPARE(localRuleNote(withPath(opened, SplitDnsPath::Tunnel, {}, false), {}), None);
        QCOMPARE(localRuleNote(withResolver(opened, QString()), {}), NeedsResolver);
        QCOMPARE(localRuleNote(withResolver(opened, u"10.0.0.1"_s), {rule}), NotCovered);
        QCOMPARE(localRuleNote(withLocalRule(opened, otherRuleId), {rule}), SelectedNotCovered);
        const auto off = with(rule, [](auto &rule) { rule.enabled = false; });
        QCOMPARE(localRuleNote(opened, {off}), RuleOff);
    }
};

QTEST_APPLESS_MAIN(SplitDnsTest)
#include "tst_split-dns.moc"
