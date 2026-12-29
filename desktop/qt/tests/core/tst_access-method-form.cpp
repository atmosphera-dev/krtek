// SPDX-License-Identifier: GPL-3.0-or-later
// With the cases of proxy-draft.spec.ts and form-errors.spec.ts.
#include "settings/access-method-form.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::proxies;
using settings::Proxy;
using settings::Shadowsocks;
using settings::Socks5Local;
using settings::Socks5Remote;
using settings::SocksLogin;

namespace {

const QStringList ciphers{u"chacha20"_s, u"aes-256-gcm"_s};

AccessMethodForm newForm() {
    return {std::nullopt, ciphers};
}

AccessMethod methodWith(const Proxy &proxy) {
    return {.id = u"1"_s, .name = u"Mine"_s, .enabled = false, .method = proxy};
}

const Shadowsocks shadowsocks{
    .ip = u"192.0.2.1"_s, .port = 8388, .password = u"secret"_s, .cipher = u"chacha20"_s};
const Socks5Remote remote{.ip = u"192.0.2.2"_s,
                          .port = 1080,
                          .login = SocksLogin{.username = u"me"_s, .password = u"secret"_s}};
const Socks5Local local{.remoteIp = u"2001:db8::1"_s,
                        .remotePort = 443,
                        .remoteProtocol = tunnel::Protocol::Udp,
                        .localPort = 1080};

Socks5Local ofNewerService() {
    auto proxy = local;
    proxy.remoteProtocol = tunnel::Protocol::Unknown;
    proxy.unknownProtocol = 7;
    return proxy;
}

void typeAll(AccessMethodForm &form, const QList<std::pair<ProxyField, QString>> &texts) {
    for (const auto &[field, text] : texts)
        form.type(field, text);
}

} // namespace

class AccessMethodFormTest : public QObject {
    Q_OBJECT

private slots:
    void givesBackWhatItWasOpenedWith_data() {
        QTest::addColumn<Proxy>("proxy");
        QTest::addColumn<ProxyType>("type");
        QTest::newRow("Shadowsocks") << Proxy(shadowsocks) << ProxyType::Shadowsocks;
        QTest::newRow("remote") << Proxy(remote) << ProxyType::Socks5Remote;
        QTest::newRow("without login")
            << Proxy(Socks5Remote{.ip = u"192.0.2.2"_s, .port = 1}) << ProxyType::Socks5Remote;
        QTest::newRow("local") << Proxy(local) << ProxyType::Socks5Local;
        QTest::newRow("newer protocol") << Proxy(ofNewerService()) << ProxyType::Socks5Local;
    }
    void givesBackWhatItWasOpenedWith() {
        QFETCH(Proxy, proxy);
        const AccessMethodForm form(methodWith(proxy), ciphers);
        QTEST(form.fields().type, "type");
        QVERIFY(form.isComplete());
        QVERIFY(!form.hasChanges());
        QCOMPARE(form.method(), methodWith(proxy));
    }

    void needsEverythingButAPassword() {
        auto form = newForm();
        QVERIFY(!form.hasChanges());
        QCOMPARE(form.fields().cipher, u"aes-256-gcm"_s);
        const QList<std::pair<ProxyField, QString>> texts{{ProxyField::Name, u"Mine"_s},
                                                          {ProxyField::Address, u"192.0.2.1"_s},
                                                          {ProxyField::Port, u"8388"_s}};
        for (const auto &[field, text] : texts) {
            QVERIFY(!form.isComplete());
            form.type(field, text);
        }
        QVERIFY(form.isComplete());
        const auto method = form.method();
        QVERIFY(method.enabled && method.id.isEmpty());
        QCOMPARE(method.name, u"Mine"_s);
        QCOMPARE(method.method,
                 (std::variant<settings::BuiltInMethod, Proxy>(Proxy(Shadowsocks{
                     .ip = u"192.0.2.1"_s, .port = 8388, .cipher = u"aes-256-gcm"_s}))));

        form.setType(ProxyType::Socks5Remote);
        QCOMPARE(form.fields().name, u"Mine"_s);
        typeAll(form, {{ProxyField::Address, u"192.0.2.1"_s}, {ProxyField::Port, u"1"_s}});
        QVERIFY(form.isComplete());
        form.setHasLogin(true);
        QVERIFY(!form.isComplete());
        form.type(ProxyField::Username, u"me"_s);
        QVERIFY(!form.isComplete());
        form.type(ProxyField::Password, u"secret"_s);
        QVERIFY(form.isComplete());
        // Without the switch the login is not sent, whatever is in its fields.
        form.setHasLogin(false);
        QVERIFY(!std::get<Socks5Remote>(std::get<Proxy>(form.method().method)).login);

        form.setType(ProxyType::Socks5Local);
        typeAll(form, {{ProxyField::Address, u"192.0.2.1"_s}, {ProxyField::Port, u"1"_s}});
        QVERIFY(!form.isComplete());
        form.type(ProxyField::LocalPort, u"1080"_s);
        QVERIFY(form.isComplete());
        form.setUsesUdp(true);
        QCOMPARE(std::get<Socks5Local>(std::get<Proxy>(form.method().method)).remoteProtocol,
                 tunnel::Protocol::Udp);
    }

    void hasChangedUntilTheFirstValuesAreBack() {
        AccessMethodForm form(methodWith(shadowsocks), ciphers);
        form.type(ProxyField::Address, u"not an address"_s);
        QVERIFY(form.hasChanges());
        form.type(ProxyField::Address, shadowsocks.ip);
        QVERIFY(!form.hasChanges());
        form.setCipher(u"aes-256-gcm"_s);
        QVERIFY(form.hasChanges());
        form.setCipher(shadowsocks.cipher);
        form.type(ProxyField::Name, u"Other"_s);
        QVERIFY(form.hasChanges());
        form.type(ProxyField::Name, u"Mine"_s);
        // Another type is a change too. With the first one its fields are back.
        form.setType(ProxyType::Socks5Local);
        QVERIFY(form.hasChanges());
        QCOMPARE(form.fields().address, QString());
        form.setType(ProxyType::Shadowsocks);
        QVERIFY(!form.hasChanges());
    }

    void takesTheCiphersWhenTheyCome() {
        AccessMethodForm form(std::nullopt, {});
        typeAll(form, {{ProxyField::Name, u"Mine"_s},
                       {ProxyField::Address, u"192.0.2.1"_s},
                       {ProxyField::Port, u"1"_s}});
        QVERIFY(!form.isComplete());
        form.setCiphers(ciphers);
        QCOMPARE(form.ciphers(), (QStringList{u"aes-256-gcm"_s, u"chacha20"_s}));
        QCOMPARE(form.fields().cipher, u"aes-256-gcm"_s);
        QVERIFY(form.isComplete());

        // That is no change by the user, and it never takes the place of a choice.
        AccessMethodForm untouched(std::nullopt, {});
        untouched.setCiphers(ciphers);
        QVERIFY(!untouched.hasChanges());
        AccessMethodForm chosen(methodWith(shadowsocks), {});
        chosen.setCiphers(ciphers);
        QCOMPARE(chosen.fields().cipher, u"chacha20"_s);
    }

    void showsTheLatestProblem() {
        auto form = newForm();
        form.setUsedNames({u"Taken"_s});
        QVERIFY(!form.shownProblem());
        form.type(ProxyField::Address, u"nonsense"_s);
        QCOMPARE(form.shownProblem(), ProxyField::Address);
        form.type(ProxyField::Port, u"70000"_s);
        QCOMPARE(form.shownProblem(), ProxyField::Port);
        form.type(ProxyField::Address, u"nonsense."_s);
        QCOMPARE(form.shownProblem(), ProxyField::Address);
        QVERIFY(form.isWrong(ProxyField::Address) && form.isWrong(ProxyField::Port));
        // The one that is left when another one is corrected. An empty field is not wrong.
        form.type(ProxyField::Address, {});
        QCOMPARE(form.shownProblem(), ProxyField::Port);
        form.type(ProxyField::Name, u"Taken"_s);
        QCOMPARE(form.shownProblem(), ProxyField::Name);
        // Fields that are gone can't be wrong.
        form.type(ProxyField::Port, u"0"_s);
        form.setType(ProxyType::Socks5Local);
        QCOMPARE(form.shownProblem(), ProxyField::Name);
        form.type(ProxyField::Name, u"Free"_s);
        QVERIFY(!form.shownProblem());
    }

    void keepsAProtocolThatItDoesNotKnow() {
        AccessMethodForm form(methodWith(ofNewerService()), ciphers);
        QVERIFY(!form.fields().knowsProtocol());
        const auto proxy = [&form] {
            return std::get<Socks5Local>(std::get<Proxy>(form.method().method));
        };
        form.type(ProxyField::Name, u"Other"_s);
        QCOMPARE(proxy(), ofNewerService());
        // Until the user chooses one.
        form.setUsesUdp(false);
        QVERIFY(form.fields().knowsProtocol());
        QCOMPARE(proxy().remoteProtocol, tunnel::Protocol::Tcp);
        QCOMPARE(proxy().unknownProtocol, 0);
    }

    void saysAgainWhatIsWrongWhenATypeComesBack() {
        AccessMethodForm form(methodWith(shadowsocks), ciphers);
        form.type(ProxyField::Address, u"nonsense"_s);
        form.setType(ProxyType::Socks5Local);
        QVERIFY(!form.shownProblem());
        form.setType(ProxyType::Shadowsocks);
        QCOMPARE(form.fields().address, u"nonsense"_s);
        QVERIFY(!form.isComplete());
        QCOMPARE(form.shownProblem(), ProxyField::Address);
    }

    void aPortIsANumber() {
        auto form = newForm();
        form.type(ProxyField::Port, u"80x"_s);
        QCOMPARE(form.fields().port, u"80"_s);
        form.type(ProxyField::Port, u"0080"_s);
        QCOMPARE(form.fields().port, u"80"_s);
        form.type(ProxyField::Port, u"0"_s);
        QCOMPARE(form.fields().port, u"0"_s);
        QVERIFY(form.isWrong(ProxyField::Port));
        form.type(ProxyField::Port, u"99999999999999999999"_s);
        QVERIFY(form.isWrong(ProxyField::Port));
        form.type(ProxyField::Port, u"65535"_s);
        QVERIFY(!form.isWrong(ProxyField::Port));
    }

    void aUsedNameIsNotTaken() {
        AccessMethodForm form(methodWith(shadowsocks), ciphers);
        form.setUsedNames({u"Mine"_s});
        QVERIFY(!form.isComplete());
        QCOMPARE(form.shownProblem(), ProxyField::Name);
        // A change elsewhere is not the latest problem of the user.
        form.type(ProxyField::Port, u"0"_s);
        form.setUsedNames({u"Mine"_s, u"Other"_s});
        QCOMPARE(form.shownProblem(), ProxyField::Port);
        form.type(ProxyField::Port, u"1"_s);
        form.setUsedNames({});
        QVERIFY(form.isComplete());
        QVERIFY(!form.shownProblem());
        // Nobody has typed a name yet.
        auto empty = newForm();
        empty.setUsedNames({QString()});
        QVERIFY(!empty.shownProblem());
    }

    void hasATextForEveryProblem() {
        const Catalog catalog;
        const auto texts = problemTexts(catalog);
        for (const auto field :
             {ProxyField::Name, ProxyField::Address, ProxyField::Port, ProxyField::LocalPort})
            QVERIFY(texts.contains(problemText(field, catalog)));
        QCOMPARE(problemText(NameError::AlreadyExists, catalog),
                 problemText(ProxyField::Name, catalog));
        QVERIFY(texts.contains(problemText(NameError::Failed, catalog)));
        QCOMPARE(proxyTypeNames(catalog),
                 (QStringList{u"Shadowsocks"_s, u"SOCKS5 remote"_s, u"SOCKS5 local"_s}));
    }
};

// Qt frees what it needs to sort the ciphers only with an application.
QTEST_GUILESS_MAIN(AccessMethodFormTest)
#include "tst_access-method-form.moc"
