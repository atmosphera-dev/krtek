// SPDX-License-Identifier: GPL-3.0-or-later
// The pages of the WireGuard tunnel as the user sees them. From test/e2e/mocked/wireguard.
#include "network-app.h"

#include <QClipboard>
#include <QFile>
#include <QJsonArray>
#include <QTemporaryDir>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

const QString key = QString::fromLatin1(QByteArray("canarycanarycanarycanarycanaryca").toBase64());

QString configuration(const QString &allowedIps = u"0.0.0.0/0"_s, const QString &more = {}) {
    return u"[Interface]\nPrivateKey = %1\nAddress = 10.8.0.2/32\nDNS = 10.8.0.1\n%3\n[Peer]\n"
           "PublicKey = CQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQk=\nAllowedIPs = %2\n"
           "Endpoint = vpn.example.net:51820\n"_s.arg(key, allowedIps, more);
}

const QString pasteRow = u"Paste configuration or link"_s;
const QString pasteField = u"Configuration or Amnezia link"_s;
const QString review = u"Review configuration"_s;
const QString useTunnel = u"Use WireGuard tunnel"_s;

QString logged;
QtMessageHandler defaultHandler = nullptr;
void remember(QtMsgType type, const QMessageLogContext &context, const QString &text) {
    logged += text;
    defaultHandler(type, context, text);
}

void paste(NetworkApp &app, const QString &text) {
    app.push(pasteRow);
    QGuiApplication::clipboard()->setText(text);
    app.press(Qt::Key_V, Qt::ControlModifier);
    QGuiApplication::clipboard()->clear();
}

void openReview(NetworkApp &app, const QString &text = configuration()) {
    paste(app, text);
    app.push(review);
    app.waitFor(u"Import WireGuard"_s);
}

const QStringList toAdd{u"Add WireGuard tunnel"_s};
const QStringList toTunnel{u"Routed ranges"_s};

} // namespace

class WireGuardWindowTest : public QObject {
    Q_OBJECT

private slots:
    void initTestCase() { defaultHandler = qInstallMessageHandler(remember); }

    void addsAPastedTunnel() {
        NetworkApp app;
        app.open(toAdd);
        QVERIFY(app.pageText().contains(u"WireGuard settings"_s));
        app.push(pasteRow);
        QTRY_COMPARE(app.focusName(), pasteField);
        QVERIFY(!app.onPage(review)->isEnabled());
        app.press(Qt::Key_Escape);
        paste(app, configuration());
        QCOMPARE(app.valueOf(pasteField), configuration());
        app.push(review);
        app.waitFor(u"Import WireGuard"_s);
        QCOMPARE(app.focusName(), u"Import WireGuard"_s);
        const QString page = app.pageText();
        for (const auto &text : {u"vpn.example.net:51820"_s, u"0.0.0.0/0"_s,
                                 u"Suggested from your tunnel address"_s, u"Keys are hidden."_s})
            QVERIFY2(page.contains(text), qPrintable(page));
        QCOMPARE(app.valueOf(u"Routed range"_s), u"10.8.0.0/24"_s);

        app.push(u"Add range"_s);
        app.enter(u"Routed range"_s, u"192.168.0.0/99"_s, 2);
        QVERIFY(!app.onPage(u"Save"_s)->isEnabled());
        app.enter(u"Routed range"_s, u"192.168.0.0/16"_s, 2);
        app.push(u"Save"_s);
        app.waitFor(useTunnel);
        QCOMPARE(app.focusName(), u"WireGuard settings"_s);
        QVERIFY(app.pageText().contains(u"10.8.0.0/24, 192.168.0.0/16"_s));
        QVERIFY(!app.isOn(useTunnel));
        QCOMPARE(app.description(useTunnel), u"Off"_s);
        app.click(u"Back"_s);
        QTRY_COMPARE(app.route(), Route::Main);
        QVERIFY(app.has(u"Routed ranges"_s));
    }

    void dropsAPastedKeyWhicheverWayTheUserLeaves_data() {
        QTest::addColumn<QString>("way");
        for (const auto *way : {"Cancel", "Escape", "Alt+Left", "Back", "gear", "service", "saved"})
            QTest::newRow(way) << QString::fromLatin1(way);
    }

    void dropsAPastedKeyWhicheverWayTheUserLeaves() {
        QFETCH(const QString, way);
        NetworkApp app;
        app.open(toAdd);
        paste(app, configuration());
        const QPointer<QQuickItem> field = app.onPage(pasteField);
        // It is in its field, and nowhere else.
        const auto holders = app.objectsWith(key);
        QVERIFY(!holders.isEmpty());
        for (const auto &holder : holders)
            QVERIFY2(holder.startsWith(u"QQuickTextEdit"_s) ||
                         (holder.startsWith(u"MultilineField"_s) && holder.endsWith(u".typed"_s)),
                     qPrintable(holder));
        // The page is still there then, and slides away.
        QString left = u"nothing"_s;
        connect(&app.session.navigation, &Navigation::shownChanged, field,
                [&] { left = field->property("text").toString(); });
        if (way == u"Cancel") {
            app.push(u"Cancel"_s);
        } else if (way == u"Escape") {
            app.press(Qt::Key_Escape);
        } else if (way == u"Alt+Left") {
            app.press(Qt::Key_Left, Qt::AltModifier);
        } else if (way == u"Back") {
            app.click(u"Back"_s);
        } else if (way == u"gear") {
            app.click(u"Settings"_s);
            QCOMPARE(left, QString());
        } else if (way == u"service") {
            app.service.stop();
            QTRY_COMPARE(app.route(), Route::Launch);
            QCOMPARE(left, QString());
        } else {
            app.push(review);
            app.waitFor(u"Import WireGuard"_s);
        }
        QTRY_VERIFY(!field);
        QCOMPARE(app.objectsWith(key), QStringList());
        QVERIFY(!logged.contains(key));
        if (way != u"gear" && way != u"service" && way != u"saved") {
            // The step was left, and not the page.
            QCOMPARE(app.route(), Route::WireGuardSettings);
            QVERIFY(app.onPage(pasteRow)->isEnabled());
            // Which has all of its place again.
            const auto *area = app.items(u"ScrollArea"_s).last();
            QCOMPARE(area->mapToScene({0, area->height()}).y(), qreal(app.window.height()));
            // Who clicks Back stays there.
            QCOMPARE(app.focusName(), way == u"Back" ? way : u"WireGuard settings"_s);
            app.click(u"Back"_s);
            QTRY_COMPARE(app.route(), Route::Main);
        }
    }

    void keepsTheTextWhenTheConfigurationIsWrong() {
        NetworkApp app;
        app.open(toAdd);
        paste(app, u"[Interface]"_s);
        app.push(review);
        QTRY_COMPARE(app.errorText(), u"This is not a WireGuard or AmneziaWG configuration."_s);
        QCOMPARE(app.valueOf(pasteField), u"[Interface]"_s);
        app.enter(pasteField, configuration());
        app.push(review);
        app.waitFor(u"Import WireGuard"_s);
    }

    void locksTheFieldWhileItIsRead() {
        NetworkApp app;
        app.service.holdNext(u"PreviewHomeImport"_s);
        app.open(toAdd);
        paste(app, configuration());
        app.takeAnnouncements();
        app.push(review);
        QTRY_VERIFY(app.pageText().contains(u"Reading configuration..."_s));
        QVERIFY(app.takeAnnouncements().contains(u"Reading configuration..."_s));
        QVERIFY(app.onPage(pasteField)->property("readOnly").toBool());
        app.push(u"Cancel"_s);
        app.release(u"PreviewHomeImport"_s);
        // The late answer opens nothing, and its draft is given back.
        app.waitForRequest(u"CancelHomeImport"_s);
        QVERIFY(app.has(pasteRow));
    }

    void closesThePageWithItsKeyWhenTheServiceStaysAway() {
        NetworkApp app;
        app.service.holdNext(u"PreviewHomeImport"_s);
        app.open(toAdd);
        paste(app, configuration());
        const QPointer<QQuickItem> field = app.onPage(pasteField);
        app.push(review);
        app.waitForRequest(u"PreviewHomeImport"_s);
        app.service.kill();
        // It waits for the service to come back first.
        QTRY_VERIFY(app.session.service.contact() != service::ServiceState::Contact::Connected);
        QCOMPARE(app.route(), Route::WireGuardSettings);
        QVERIFY(app.pageText().contains(u"Reading configuration..."_s));
        QTRY_COMPARE_WITH_TIMEOUT(app.route(), Route::Launch, 30000);
        QTRY_VERIFY(!field);
        QCOMPARE(app.objectsWith(key), QStringList());
        QVERIFY(!logged.contains(key));
    }

    void addsATunnelThatIsTyped() {
        NetworkApp app;
        app.open(toAdd);
        app.push(u"Enter manually"_s);
        QTRY_VERIFY(app.onPage(u"Private key"_s)->hasActiveFocus());
        for (const auto &name : {u"Private key"_s, u"Preshared key (optional)"_s}) {
            app.enter(name, key);
            QVERIFY(QAccessible::queryAccessibleInterface(app.onPage(name))->state().passwordEdit);
        }
        app.enter(u"Tunnel addresses"_s, u"10.8.0.2/32"_s);
        app.enter(u"Peer public key"_s, u"CQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQk="_s);
        app.enter(u"Allowed IPs"_s, u"0.0.0.0/0"_s);
        QVERIFY(!app.onPage(review)->isEnabled());
        app.enter(u"Peer endpoint"_s, u"vpn.example.net:51820"_s);

        // Something was typed, so Back asks, and first about the step.
        app.click(u"Back"_s);
        QTRY_VERIFY(app.dialogText().contains(u"Discard changes?"_s));
        app.answer(u"Keep editing"_s);
        QTRY_COMPARE(app.dialogText(), QString());
        app.push(review);
        app.waitFor(u"Import WireGuard"_s);
        QTRY_COMPARE(app.objectsWith(key), QStringList());
        QVERIFY(!logged.contains(key));

        app.press(Qt::Key_Escape);
        QTRY_VERIFY(app.has(pasteRow));
        QCOMPARE(app.route(), Route::WireGuardSettings);
        app.push(u"Enter manually"_s);
        app.enter(u"DNS (optional)"_s, u"10.8.0.1"_s);
        app.press(Qt::Key_Escape);
        app.answer(u"Discard"_s);
        QTRY_VERIFY(app.has(pasteRow));
        QCOMPARE(app.route(), Route::WireGuardSettings);
    }

    void dropsTypedKeysWhenThePageIsLeft() {
        NetworkApp app;
        app.open(toAdd);
        app.push(u"Enter manually"_s);
        app.enter(u"Private key"_s, key);
        const QPointer<QQuickItem> field = app.onPage(u"Private key"_s);
        QCOMPARE(field->property("text").toString(), key);
        QString left = u"nothing"_s;
        connect(&app.session.navigation, &Navigation::shownChanged, field,
                [&] { left = field->property("text").toString(); });
        app.click(u"Settings"_s, QAccessible::Button);
        app.answer(u"Discard"_s);
        QTRY_COMPARE(app.route(), Route::Settings);
        QCOMPARE(left, QString());
        QTRY_VERIFY(!field);
        QCOMPARE(app.objectsWith(key), QStringList());
    }

    void endsBelowItsLastLine() {
        NetworkApp app;
        app.open(toAdd);
        openReview(app);
        // What is not seen takes no place.
        QVERIFY2(app.emptyEnd() < 17, qPrintable(QString::number(app.emptyEnd())));
        app.press(Qt::Key_Escape);
        app.push(u"Enter manually"_s);
        // The space around the last field, and the gap before the line that says "Reading ...".
        QVERIFY2(app.emptyEnd() < 53, qPrintable(QString::number(app.emptyEnd())));
    }

    void setsUpSplitDnsWithTheTunnel() {
        NetworkApp app;
        app.open(toAdd);
        openReview(app);
        app.push(u"Use for Split DNS"_s);
        QVERIFY(!app.onPage(u"Save"_s)->isEnabled());
        app.enter(u"Domain"_s, u"home.arpa"_s);
        QCOMPARE(app.valueOf(u"DNS server IP"_s), u"10.8.0.1"_s);
        QVERIFY(app.pageText().contains(u"Includes subdomains, like nas.home.arpa."_s));
        app.push(u"Save"_s);
        app.waitFor(useTunnel);
        QCOMPARE(app.description(u"Split DNS"_s), u"On"_s);
    }

    void takesNoChangesWhileItSaves() {
        NetworkApp app;
        app.open(toAdd);
        openReview(app);
        app.push(u"Use for Split DNS"_s);
        app.enter(u"Domain"_s, u"home.arpa"_s);
        app.service.holdNext(u"ConfirmHomeImport"_s);
        app.push(u"Save"_s);
        waitForCall(app.service, u"ConfirmHomeImport"_s);
        for (const auto &name : {u"Routed range"_s, u"Domain"_s, u"DNS server IP"_s}) {
            const QString before = app.valueOf(name);
            app.push(name);
            app.type(u"x"_s);
            QCOMPARE(app.valueOf(name), before);
        }
        app.push(u"Remove range 1"_s);
        QCOMPARE(app.valueOf(u"Routed range"_s), u"10.8.0.0/24"_s);
        // A second press saves nothing twice.
        QVERIFY(app.onPage(u"Save"_s)->isEnabled());
        app.push(u"Save"_s);
        QVERIFY(!app.service.takeCalls().contains(u"ConfirmHomeImport"_s));
        // Nobody leaves in the middle of it.
        app.press(Qt::Key_Escape);
        QCOMPARE(app.dialogText(), QString());
        QVERIFY(app.has(u"Import WireGuard"_s));
    }

    void saysWhenAReviewHasExpired() {
        NetworkApp app;
        app.open(toAdd);
        openReview(app);
        app.service.control(u"expire_draft"_s);
        app.push(u"Save"_s);
        QTRY_COMPARE(app.errorText(),
                     u"This review expired. Cancel and import the configuration again."_s);
        QVERIFY(!app.onPage(u"Save"_s)->isEnabled());
        // Nothing was changed, so there is nothing to ask.
        app.push(u"Cancel"_s);
        QTRY_VERIFY(app.has(pasteRow));
    }

    void staysUsableWhenTheServiceCanNotImport() {
        NetworkApp app(u"old-service"_s);
        app.open(toAdd);
        QCOMPARE(app.pageText().count(u"This is not available in this version yet."_s), 1);
        for (const auto &name : {pasteRow, u"Choose .conf or .vpn file"_s, u"Enter manually"_s})
            QVERIFY(!app.onPage(name)->isEnabled());
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.route(), Route::Main);
    }

    void saysThatTheSettingsCanNotBeRead() {
        NetworkApp app(u"unreadable-policy"_s);
        app.open(toAdd);
        QVERIFY(!app.pageText().contains(pasteRow));
        QVERIFY(app.pageText().split(u'\n').size() == 2);
    }

    void movesNothingWhenTheStateChanges() {
        NetworkApp app(u"tunnel-saved"_s);
        app.open(toTunnel);
        for (const auto &size : bothSizes) {
            app.showScene(u"tunnel-saved"_s);
            app.resize(size);
            const auto expected = app.positions();
            QVERIFY(expected.size() > 7);
            const QMap<QString, QString> states{
                {u"tunnel-connected"_s, u"Connected. Last handshake"_s},
                {u"tunnel-connecting"_s, u"Connecting..."_s},
                {u"tunnel-waits-for-mullvad"_s, u"Waiting for Mullvad"_s},
                {u"tunnel-without-network"_s, u"Waiting for network"_s},
                {u"tunnel-paused"_s, u"Paused on Burrow"_s},
                {u"tunnel-failed"_s, u"Can’t start the tunnel. Krtek keeps trying."_s},
                {u"tunnel-problem-keys-unreadable"_s,
                 u"The keys of this tunnel can’t be read now. Krtek keeps trying."_s},
                {u"tunnel-problem-server-not-found"_s,
                 u"The server’s name was not found. Krtek keeps trying."_s},
                {u"tunnel-problem-no-network"_s, u"There is no network. Krtek keeps trying."_s},
                {u"tunnel-problem-no-answer"_s,
                 u"No answer from the server. Krtek keeps trying."_s},
                {u"tunnel-problem-system-refused"_s,
                 u"The system refused the tunnel. Krtek keeps trying."_s},
                {u"tunnel-problem-configuration-unusable"_s,
                 u"This configuration can’t be used here. Krtek keeps trying."_s},
                {u"tunnel-problem-mullvad-not-connected"_s, u"Waiting for Mullvad"_s},
                {u"tunnel-without-keys"_s,
                 u"The keys of this tunnel are gone or damaged. Import the configuration again."_s},
                {u"unprotected"_s, u"Not protected"_s},
            };
            for (const auto &[scene, text] : states.asKeyValueRange()) {
                app.showScene(scene);
                QTRY_VERIFY2(app.description(useTunnel).startsWith(text),
                             qPrintable(scene + app.description(useTunnel)));
                QCOMPARE(app.positions(), expected);
                QCOMPARE(app.stickingOut(), QStringList());
            }
            QVERIFY(app.pageText().contains(u"can go out directly"_s));
        }
    }

    void saysThatADamagedSettingKeepsTheTunnelOff() {
        NetworkApp app(u"damaged-tunnel"_s);
        app.open(toTunnel);
        for (const auto &size : bothSizes) {
            app.resize(size);
            QCOMPARE(
                app.description(useTunnel),
                u"A damaged setting keeps this tunnel off. Check its ranges and conditions."_s);
            QCOMPARE(app.stickingOut(), QStringList());
        }
        app.push(useTunnel);
        QTRY_VERIFY(!app.isOn(useTunnel));
        QCOMPARE(app.description(useTunnel), u"Off"_s);
    }

    void showsLongNamesInside() {
        NetworkApp app(u"long-names"_s);
        app.open(toTunnel);
        for (const auto &size : bothSizes) {
            app.resize(size);
            QCOMPARE(app.stickingOut(), QStringList());
        }
    }

    void saysWhichRangesAreOnlyBlocked() {
        NetworkApp app(u"logged-in"_s);
        app.open(toAdd);
        openReview(app, configuration(u"10.8.0.0/16"_s));
        const QString text = u"Not in the Allowed IPs of the tunnel, so only blocked: "_s;
        app.push(u"Add range"_s);
        app.enter(u"Routed range"_s, u"192.168.7.0/24"_s, 2);
        QCOMPARE(app.pageText().count(text + u"192.168.7.0/24"_s), 1);
        app.push(u"Save"_s);
        app.waitFor(useTunnel);
        QVERIFY(app.pageText().contains(text + u"192.168.7.0/24"_s));
        app.open({u"Edit"_s});
        app.enter(u"Routed range"_s, u"10.8.7.0/24"_s, 2);
        QVERIFY(!app.pageText().contains(text));
    }

    void switchesTheTunnelAndItsRoute() {
        NetworkApp app(u"tunnel-saved"_s);
        app.open(toTunnel);
        app.push(useTunnel);
        QTRY_VERIFY(app.isOn(useTunnel));
        app.push(u"Route through Mullvad"_s);
        QTRY_VERIFY(app.isOn(u"Route through Mullvad"_s));
        QVERIFY(app.policy().tunnels.first().enabled);
        QVERIFY(app.policy().tunnels.first().throughMullvad);
    }

    void doesNotTurnOnATunnelWithoutKeys() {
        NetworkApp app(u"tunnel-without-keys"_s);
        app.open(toTunnel);
        QVERIFY(app.onPage(useTunnel)->isEnabled());
        app.push(useTunnel);
        QTRY_VERIFY(!app.isOn(useTunnel));
        app.sendStatus(u"home_tunnel_status"_s, {{u"error"_s, u"CREDENTIALS_UNAVAILABLE"_s}});
        QTRY_VERIFY(!app.onPage(useTunnel)->isEnabled());
        QVERIFY(app.onPage(u"Route through Mullvad"_s)->isEnabled());
    }

    void saysInTheLeftColumnWhyAChangeWasNotSaved() {
        NetworkApp app(u"tunnel-saved"_s);
        app.open(toTunnel);
        const auto expected = app.positions();
        app.service.failNext(u"SetLocalNetworkAccess"_s, u"INTERNAL"_s);
        app.push(useTunnel);
        app.waitFor(u"Not saved. The settings from before still apply."_s);
        QVERIFY(!app.isOn(useTunnel));
        // The notice brings its own button.
        const auto now = app.positions();
        for (const auto &place : expected)
            QVERIFY(now.contains(place));
    }

    void deletesTheTunnelOnlyAfterAQuestion() {
        NetworkApp app(u"tunnel-saved"_s);
        app.open(toTunnel);
        app.push(u"Delete"_s);
        QTRY_VERIFY(
            app.dialogText().contains(u"This removes the WireGuard tunnel configuration"_s));
        QCOMPARE(app.focusName(), u"Cancel"_s);
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.dialogText(), QString());
        QCOMPARE(app.route(), Route::WireGuardSettings);
        QCOMPARE(app.focusName(), u"Delete"_s);
        app.push(u"Delete"_s);
        app.answer(u"Delete"_s);
        QTRY_VERIFY(app.has(pasteRow));
        QTRY_COMPARE(app.dialogText(), QString());
        QCOMPARE(app.focusName(), u"WireGuard settings"_s);
    }

    void saysWhyTheTunnelCanNotBeDeleted() {
        NetworkApp app(u"split-dns"_s);
        app.open(toTunnel);
        app.push(u"Delete"_s);
        app.answer(u"Delete"_s);
        QTRY_VERIFY(app.dialogText().contains(u"Split DNS uses the WireGuard tunnel."_s));
        app.answer(u"Cancel"_s);
        QTRY_COMPARE(app.dialogText(), QString());
        QVERIFY(app.has(useTunnel));
        app.push(u"Delete"_s);
        QTRY_VERIFY(app.dialogText().contains(u"This removes"_s));
    }

    void asksAgainAboutAnotherTunnel() {
        NetworkApp app(u"tunnel-saved"_s);
        app.open(toTunnel);
        app.push(u"Delete"_s);
        app.showScene(u"tunnel-replaced"_s);
        app.answer(u"Delete"_s);
        QTRY_VERIFY(
            app.dialogText().contains(u"The WireGuard tunnel or local settings changed."_s));
        app.answer(u"Delete"_s);
        QTRY_VERIFY(app.dialogText().contains(u"This removes"_s));
        QCOMPARE(app.policy().tunnels.size(), 1);
        app.answer(u"Delete"_s);
        QTRY_VERIFY(app.has(pasteRow));
    }

    void opensADialogOfItsOwnWithoutAPortal() {
        NetworkApp app;
        app.open(toAdd);
        app.push(u"Choose .conf or .vpn file"_s);
        auto *loader = app.part(u"own-file-dialog"_s);
        QObject *dialog = nullptr;
        QTRY_VERIFY((dialog = loader->property("item").value<QObject *>()));
        QVERIFY(dialog->property("visible").toBool());
        QVERIFY(!app.onPage(pasteRow)->isEnabled());
        QVERIFY(QMetaObject::invokeMethod(dialog, "reject"));
        QTRY_VERIFY(app.onPage(pasteRow)->isEnabled());
    }

    void savesChangedRanges() {
        NetworkApp app(u"tunnel-saved"_s);
        app.open(toTunnel + QStringList{u"Edit"_s});
        QVERIFY(!app.onPage(u"Save ranges"_s)->isEnabled());
        app.push(u"Add range"_s);
        QCOMPARE(app.window.activeFocusItem(), app.onPage(u"Routed range"_s, 2));
        app.type(u"10.9.0.0/24"_s);
        app.push(u"Save ranges"_s);
        QTRY_COMPARE(app.route(), Route::WireGuardSettings);
        QTRY_VERIFY(app.pageText().contains(u"10.8.0.0/24, 10.9.0.0/24"_s));
    }

    void asksBeforeChangesAreLost() {
        NetworkApp app(u"tunnel-saved"_s);
        app.open(toTunnel + QStringList{u"Edit"_s});
        app.push(u"Add range"_s);
        app.type(u"10.9.0.0/24"_s);
        const QList<std::function<void()>> ways{
            [&] { app.click(u"Back"_s); }, [&] { app.press(Qt::Key_Escape); },
            [&] { app.push(u"Cancel"_s); }, [&] { app.click(u"Settings"_s, QAccessible::Button); },
            [&] { app.click(app.items(u"AccountButton"_s).first()); }};
        for (const auto &leave : ways) {
            leave();
            QTRY_VERIFY(app.dialogText().contains(u"Discard changes?"_s));
            app.press(Qt::Key_Escape);
            QTRY_COMPARE(app.dialogText(), QString());
            QCOMPARE(app.route(), Route::WireGuardRanges);
            QCOMPARE(app.valueOf(u"Routed range"_s, 2), u"10.9.0.0/24"_s);
        }
        app.click(u"Settings"_s, QAccessible::Button);
        app.answer(u"Discard"_s);
        QTRY_COMPARE(app.route(), Route::Settings);
        QCOMPARE(app.policy().tunnels.first().routedRanges, QStringList{u"10.8.0.0/24"_s});
    }

    void asksBeforeItReplacesOtherRanges() {
        NetworkApp app(u"tunnel-saved"_s);
        app.open(toTunnel + QStringList{u"Edit"_s});
        app.enter(u"Routed range"_s, u"10.9.0.0/24"_s);
        app.changePolicy(withTunnel(app, {{u"routed_prefixes"_s, QJsonArray{u"10.7.0.0/24"_s}}}));
        app.push(u"Save ranges"_s);
        QTRY_COMPARE(app.errorText(),
                     u"This was also changed somewhere else. Your changes are still here. Save "
                     "replaces the other change."_s);
        QCOMPARE(app.valueOf(u"Routed range"_s), u"10.9.0.0/24"_s);
        app.push(u"Save ranges"_s);
        QTRY_COMPARE(app.route(), Route::WireGuardSettings);
        QTRY_VERIFY(app.pageText().contains(u"10.9.0.0/24"_s));
    }

    void namesWhatIsWrongWithARange() {
        NetworkApp app(u"tunnel-saved"_s);
        app.open(toTunnel + QStringList{u"Edit"_s});
        app.enter(u"Routed range"_s, u"0.0.0.0/0"_s);
        QVERIFY(app.pageText().contains(u"Default routes can’t be selected. Choose specific"_s));
        QVERIFY(!app.onPage(u"Add range"_s)->isEnabled());
        app.push(u"Remove range 1"_s);
        QCOMPARE(app.focusName(), u"Routed range"_s);
        QCOMPARE(app.valueOf(u"Routed range"_s), QString());
    }

    void keepsTheRangesWhileTheServiceIsAway() {
        NetworkApp app(u"tunnel-saved"_s);
        app.open(toTunnel + QStringList{u"Edit"_s});
        app.enter(u"Routed range"_s, u"10.9.0.0/24"_s);
        app.service.holdNext(u"SetLocalNetworkAccess"_s);
        app.push(u"Save ranges"_s);
        waitForCall(app.service, u"SetLocalNetworkAccess"_s);
        app.service.kill();
        // The app waits for the service to come back first.
        QTRY_VERIFY_WITH_TIMEOUT(!app.errorText().isEmpty(), 30000);
        QCOMPARE(app.route(), Route::WireGuardRanges);
        QCOMPARE(app.valueOf(u"Routed range"_s), u"10.9.0.0/24"_s);
        app.push(u"Cancel"_s);
        app.answer(u"Discard"_s);
        QTRY_COMPARE(app.route(), Route::Launch);
    }

private:
    // The stored tunnel with something else in it, for `changePolicy`.
    static QJsonObject withTunnel(NetworkApp &app, const QJsonObject &change) {
        auto tunnel =
            app.service.control(u"settings"_s)[u"local_network_access"_s][u"home_tunnels"_s][0]
                .toObject();
        return {{u"home_tunnels"_s, QJsonArray{changed(tunnel, change)}}};
    }
};

QTEST_MAIN(WireGuardWindowTest)
#include "tst_wireguard-window.moc"
