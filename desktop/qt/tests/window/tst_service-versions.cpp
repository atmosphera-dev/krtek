// SPDX-License-Identifier: GPL-3.0-or-later
// A service from before it said why something doesn't work, and one with words and numbers that this app
// doesn't know. Either way the app says what it always could, and everything can be used.
#include "network-app.h"

#include <QJsonArray>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

const QString configuration =
    u"[Interface]\nPrivateKey = CQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQk=\n"
    "Address = 10.8.0.2/32\n[Peer]\n"
    "PublicKey = CQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQk=\n"
    "AllowedIPs = 10.8.0.0/24\nEndpoint = vpn.example.net:51820\n"_s;
const QString useTunnel = u"Use WireGuard tunnel"_s;
constexpr int unknown = 99;

QString noticeText(NetworkApp &app) {
    return app.item(u"notice-slot"_s)
        ->findChild<QObject *>(u"notice"_s)
        ->property("text")
        .toString();
}

void failAlways(NetworkApp &app, const QString &call, const QString &code, const QByteArray &word) {
    app.service.control(u"fail"_s, {{u"call"_s, call},
                                    {u"code"_s, code},
                                    {u"details"_s, QString::fromLatin1(word.toBase64())},
                                    {u"times"_s, 9}});
}

} // namespace

class ServiceVersionsTest : public QObject {
    Q_OBJECT

private slots:
    // What users read, and not the hints for those who write it.
    void saysWhatIsNew() {
        const auto changes = versions::parseChangelog(app::Versions::writtenChanges());
        QCOMPARE_GT(changes.size(), 0);
        QCOMPARE_LE(changes.size(), 8);
        for (const QString &change : changes) {
            QVERIFY2(change.endsWith(u'.') && !change.startsWith(u'['), qPrintable(change));
            QVERIFY2(!change.contains(u"release"_s, Qt::CaseInsensitive), qPrintable(change));
        }
    }

    void saysThatTheTunnelCanNotStart_data() {
        QTest::addColumn<QJsonObject>("more");
        QTest::newRow("older service") << QJsonObject();
        QTest::newRow("newer service") << QJsonObject{{u"problem"_s, unknown}};
    }

    void saysThatTheTunnelCanNotStart() {
        QFETCH(const QJsonObject, more);
        NetworkApp app(u"tunnel-failed"_s);
        app.sendStatus(u"home_tunnel_status"_s, changed({{u"error"_s, u"CARRIER_FAILED"_s}}, more));
        app.open({u"Routed ranges"_s});
        QCOMPARE(app.description(useTunnel), u"Can’t start the tunnel. Krtek keeps trying."_s);
        app.sendStatus(u"home_tunnel_status"_s, changed({{u"connecting"_s, QJsonObject()}}, more));
        QTRY_COMPARE(app.description(useTunnel), u"Connecting..."_s);
        QVERIFY(app.onPage(useTunnel)->isEnabled());
    }

    void saysThatSomethingWasNotSaved_data() {
        QTest::addColumn<QByteArray>("word");
        QTest::newRow("older service") << QByteArray();
        QTest::newRow("newer service") << "not_saved_full_moon"_ba;
    }

    void saysThatSomethingWasNotSaved() {
        QFETCH(const QByteArray, word);
        const auto notSaved = u"Not saved. The settings from before still apply."_s;
        NetworkApp app(u"tunnel-saved"_s);
        app.open({u"Routed ranges"_s});
        failAlways(app, u"SetLocalNetworkAccess"_s, u"INTERNAL"_s, word);
        app.push(useTunnel);
        QTRY_VERIFY(app.has(notSaved));
        failAlways(app, u"DeleteHomeTunnel"_s, u"INTERNAL"_s, word);
        app.push(u"Delete"_s);
        app.answer(u"Delete"_s);
        QTRY_VERIFY(app.dialogText().contains(u"The tunnel was not deleted."_s));
    }

    void saysWhatIsWrongWithAnImport_data() {
        QTest::addColumn<QJsonObject>("refusal");
        QTest::addColumn<QString>("text");
        const QJsonObject setting{{u"reason"_s, u"INVALID_FIELD"_s}, {u"field"_s, u"MTU"_s}};
        QTest::newRow("older service") << setting << u"MTU has a wrong value."_s;
        QTest::newRow("unknown fault")
            << changed(setting, {{u"fault"_s, unknown}}) << u"MTU has a wrong value."_s;
        QTest::newRow("unknown reason") << QJsonObject{{u"reason"_s, unknown}}
                                        << u"This is not a WireGuard or AmneziaWG configuration."_s;
    }

    void saysWhatIsWrongWithAnImport() {
        QFETCH(const QJsonObject, refusal);
        QFETCH(const QString, text);
        NetworkApp app;
        app.service.control(u"answer"_s, {{u"call"_s, u"PreviewHomeImport"_s},
                                          {u"type"_s, u"HomeImportResult"_s},
                                          {u"value"_s, QJsonObject{{u"refusal"_s, refusal}}}});
        app.open({u"Add WireGuard tunnel"_s});
        app.push(u"Paste configuration or link"_s);
        app.enter(u"Configuration or Amnezia link"_s, configuration);
        app.push(u"Review configuration"_s);
        QTRY_COMPARE(app.errorText(), text);
        // The next one can be read.
        app.push(u"Review configuration"_s);
        app.waitFor(u"Import WireGuard"_s);
    }

    // Lockdown mode is on, and nothing says whether the block is there or why it isn't.
    void claimsNothingAboutTheFirewallOfAnOlderService() {
        NetworkApp app(u"locked-down"_s);
        QVERIFY(noticeText(app).contains(u"Lockdown mode"_s));
        QVERIFY(!noticeText(app).contains(u"nothing is blocked"_s));
    }

    void warnsAboutTheFirewallOfANewerService() {
        NetworkApp app(u"blocked"_s);
        app.sendStatus(u"local_network_status"_s,
                       {{u"mullvad_table"_s, unknown}, {u"split_dns"_s, unknown}});
        QTRY_VERIFY2(noticeText(app).contains(u"so nothing is blocked"_s),
                     qPrintable(noticeText(app)));
    }

    // A status with something in it that can't be read says nothing, but takes nothing away.
    void keepsSplitDnsUsableWithoutItsStatus() {
        NetworkApp app(u"split-dns"_s);
        app.sendStatus(
            u"local_network_status"_s,
            {{u"observer_available"_s, true},
             {u"split_dns"_s, u"SPLIT_DNS_ACTIVE"_s},
             {u"blocked_dns"_s, QJsonArray{QJsonObject{{u"address"_s, u"192.0.2.53:53"_s},
                                                       {u"reason"_s, unknown}}}}});
        app.open(Route::SplitDns);
        QVERIFY(!app.pageText().contains(u"a DNS server is blocked"_s));
        QVERIFY(app.onPage(u"Use Split DNS"_s)->isEnabled());
        app.push(u"Use Split DNS"_s);
        QTRY_VERIFY(!app.policy().splitDns.enabled);
    }
};

QTEST_MAIN(ServiceVersionsTest)
#include "tst_service-versions.moc"
