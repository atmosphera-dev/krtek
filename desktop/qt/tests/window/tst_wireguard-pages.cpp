// SPDX-License-Identifier: GPL-3.0-or-later
// The classes behind the pages of the WireGuard tunnel, against the fake service.
#include "auto-switch-controller.h"
#include "file-portal.h"
#include "ranges-controller.h"
#include "session-for-tests.h"
#include "wireguard-controller.h"

#include <QFile>
#include <QJsonArray>
#include <QMetaProperty>
#include <QPainter>
#include <QSignalSpy>
#include <QTemporaryDir>

#include <ZXing/BitMatrix.h>
#include <ZXing/MultiFormatWriter.h>

using namespace Qt::StringLiterals;
using namespace krtek;
using networks::WireGuardStep;

namespace {

const QByteArray key = QByteArray("canarycanarycanarycanarycanaryca").toBase64();
const QByteArray configuration = "[Interface]\nPrivateKey = " + key +
                                 "\nAddress = 10.9.0.2/32\nDNS = 10.9.0.1\nTable = off\n"
                                 "[Peer]\nPublicKey = " +
                                 key + "\nAllowedIPs = 10.9.0.0/24, 0.0.0.0/0\n" +
                                 "Endpoint = home.example.net:51820\n";

QString logged;
QtMessageHandler defaultHandler = nullptr;
void remember(QtMsgType type, const QMessageLogContext &context, const QString &text) {
    logged += text;
    defaultHandler(type, context, text);
}

QImage qrCode(const QByteArray &contents) {
    QT_WARNING_PUSH
    QT_WARNING_DISABLE_DEPRECATED
    const auto code = ZXing::MultiFormatWriter(ZXing::BarcodeFormat::QRCode)
                          .setMargin(4)
                          .encode(contents.toStdString(), 0, 0);
    QT_WARNING_POP
    constexpr int dot = 4;
    QImage image(code.width() * dot, code.height() * dot, QImage::Format_ARGB32);
    image.fill(Qt::transparent);
    QPainter painter(&image);
    for (int y = 0; y < code.height(); ++y) {
        for (int x = 0; x < code.width(); ++x) {
            if (code.get(x, y))
                painter.fillRect(x * dot, y * dot, dot, dot, Qt::black);
        }
    }
    return image;
}

QVariantMap filledForm() {
    return {{u"privateKey"_s, QString::fromLatin1(key)},
            {u"addresses"_s, u"10.9.0.2/32"_s},
            {u"publicKey"_s, QString::fromLatin1(key)},
            {u"allowedIps"_s, u"10.9.0.0/24"_s},
            {u"endpoint"_s, u"home.example.net:51820"_s}};
}

} // namespace

class WireGuardPagesTest : public QObject {
    Q_OBJECT

private slots:
    void initTestCase() { defaultHandler = qInstallMessageHandler(remember); }

    void importsAPastedTunnel() {
        SessionForTests app(u"logged-in"_s);
        app::WireGuardController page(app.session);
        QCOMPARE(page.step(), WireGuardStep::Choices);
        QVERIFY(page.canImport());
        QString readable;
        connect(&page, &app::WireGuardController::changed, [&] { readable += readableText(page); });
        page.paste();
        QCOMPARE(page.step(), WireGuardStep::Paste);
        QVERIFY(!page.canSave());
        page.noteText(u" \n"_s);
        QVERIFY(!page.canSave());
        page.noteText(QString::fromUtf8(configuration));
        QVERIFY(page.canSave());
        page.reviewText(QString::fromUtf8(configuration));
        QVERIFY(page.isReading());
        QTRY_COMPARE(page.step(), WireGuardStep::Review);
        QCOMPARE(page.title(), u"Import WireGuard"_s);
        QCOMPARE(page.review().endpoint, u"home.example.net:51820"_s);
        QCOMPARE(page.review().ignored, u"Table"_s);
        QCOMPARE(page.review().defaultRoutes, QStringList{u"0.0.0.0/0"_s});
        QCOMPARE(page.ranges()->texts(), QStringList{u"10.9.0.0/24"_s});
        QVERIFY(page.canSave());

        page.ranges()->edit(0, u"0.0.0.0/0"_s);
        QVERIFY(!page.canSave());
        QVERIFY(page.errorText().startsWith(u"Default routes"_s));
        page.ranges()->edit(0, u"10.9.0.0/25"_s);
        page.setUsesSplitDns(true);
        QVERIFY(!page.canSave());
        page.splitDns()->domains()->edit(0, u"home.arpa"_s);
        QCOMPARE(page.splitDns()->state().resolver, u"10.9.0.1"_s);
        QVERIFY(page.canSave());
        page.save();
        QVERIFY(page.isSaving());
        QTRY_COMPARE(page.step(), WireGuardStep::Tunnel);
        QCOMPARE(app.policy().tunnels.first().routedRanges, QStringList{u"10.9.0.0/25"_s});
        QCOMPARE(app.policy().splitDns.suffixes, QStringList{u"home.arpa."_s});
        QCOMPARE(app.policy().splitDns.tunnel->id, app.policy().tunnels.first().id);
        QVERIFY(!page.tunnel().isOn);
        QCOMPARE(app.route(), Route::Main);

        // It has seen what it was looking for, so this can fail.
        QVERIFY(readable.contains(u"home.example.net"_s));
        QVERIFY(!readable.contains(QString::fromLatin1(key)));
        QVERIFY(!readable.contains(u"canary"_s));
        QVERIFY(!logged.contains(QString::fromLatin1(key)));
    }

    void entersATunnelByHand() {
        SessionForTests app(u"logged-in"_s);
        app::WireGuardController page(app.session);
        QCOMPARE(page.manualFields().size(), 9);
        page.enterManually();
        QCOMPARE(page.step(), WireGuardStep::Manual);
        auto form = filledForm();
        form.remove(u"endpoint"_s);
        page.noteForm(form);
        QVERIFY(!page.canSave());
        // Something was typed, so the user is asked.
        page.cancel();
        QVERIFY(page.question()->asking());
        page.question()->keepEditing();
        page.noteForm(filledForm());
        page.reviewForm(filledForm());
        QTRY_COMPARE(page.step(), WireGuardStep::Review);
        QVERIFY(!readableText(page).contains(QString::fromLatin1(key)));

        form[u"endpoint"_s] = u"nowhere"_s;
        page.cancel();
        QTRY_COMPARE(page.step(), WireGuardStep::Choices);
        page.enterManually();
        page.noteForm(form);
        page.reviewForm(form);
        QTRY_COMPARE(page.errorText(), u"Endpoint has a wrong value."_s);
        QCOMPARE(page.step(), WireGuardStep::Manual);
    }

    void releasesTheDraftWhicheverWayTheUserLeaves() {
        SessionForTests app(u"logged-in"_s);
        auto page = std::make_unique<app::WireGuardController>(app.session);
        const auto review = [&page] {
            page->paste();
            page->noteText(u"x"_s);
            page->reviewText(QString::fromUtf8(configuration));
        };
        review();
        QTRY_COMPARE(page->step(), WireGuardStep::Review);
        page->cancel();
        QCOMPARE(page->step(), WireGuardStep::Choices);
        waitForCall(app.service, u"CancelHomeImport"_s);
        // The answer comes when nobody is there any more.
        app.service.holdNext(u"PreviewHomeImport"_s);
        review();
        waitForCall(app.service, u"PreviewHomeImport"_s);
        page.reset();
        app.service.release(u"PreviewHomeImport"_s);
        waitForCall(app.service, u"CancelHomeImport"_s);
    }

    // The service goes away while it reads, and is started again.
    void readsAgainWhenTheServiceIsBack() {
        SessionForTests app(u"logged-in"_s);
        app.session.navigation.push(Route::WireGuardSettings);
        app::WireGuardController page(app.session);
        page.paste();
        page.noteText(u"x"_s);
        app.service.holdNext(u"PreviewHomeImport"_s);
        page.reviewText(QString::fromUtf8(configuration));
        waitForCall(app.service, u"PreviewHomeImport"_s);
        app.service.kill();
        QTRY_VERIFY(app.session.service.contact() != service::ServiceState::Contact::Connected);
        QVERIFY(page.isReading());
        QCOMPARE(page.step(), WireGuardStep::Paste);
        QCOMPARE(app.route(), Route::WireGuardSettings);
        app.service.start(u"logged-in"_s);
        QTRY_COMPARE(page.step(), WireGuardStep::Review);
        QCOMPARE(page.review().endpoint, u"home.example.net:51820"_s);
        QCOMPARE(app.route(), Route::WireGuardSettings);
        QCOMPARE(page.errorText(), QString());
    }

    void waitsForAServiceOnlyIfItIsAway() {
        SessionForTests app(u"logged-in"_s);
        app::NetworkCalls calls(app.session.client, app.session.service, {},
                                std::chrono::milliseconds(200));
        // It is there, so the refusal was its own.
        QCOMPARE(calls.serviceIsBack().result(), false);
        app.service.kill();
        QTRY_VERIFY(!app.session.client.isConnected());
        const auto staysAway = calls.serviceIsBack();
        QVERIFY(!staysAway.isFinished());
        QTRY_VERIFY(staysAway.isFinished());
        QCOMPARE(staysAway.result(), false);
    }

    void saysWhenTheReviewIsTooOld() {
        SessionForTests app(u"logged-in"_s);
        app::WireGuardController page(app.session);
        page.paste();
        page.noteText(u"x"_s);
        page.reviewText(QString::fromUtf8(configuration));
        QTRY_COMPARE(page.step(), WireGuardStep::Review);
        app.service.control(u"expire_draft"_s);
        page.save();
        QTRY_VERIFY(page.errorText().startsWith(u"This review expired."_s));
        QVERIFY(!page.canSave());
        QCOMPARE(page.step(), WireGuardStep::Review);
    }

    void savesAnImportAlthoughOtherSettingsHaveChanged() {
        SessionForTests app(u"tunnel-saved"_s);
        app::WireGuardController page(app.session);
        page.paste();
        page.noteText(u"x"_s);
        page.reviewText(QString::fromUtf8(configuration));
        QTRY_COMPARE(page.step(), WireGuardStep::Review);
        // Turning the tunnel on during the review is no conflict either.
        app.changePolicy({{u"enabled"_s, true}});
        page.save();
        QTRY_COMPARE(page.step(), WireGuardStep::Tunnel);
        QCOMPARE(page.errorText(), QString());
    }

    void replacesATunnelThatChangedMeanwhileOnlyWithASecondSave() {
        SessionForTests app(u"tunnel-saved"_s);
        app::WireGuardController page(app.session);
        page.paste();
        page.noteText(u"x"_s);
        page.reviewText(QString::fromUtf8(configuration));
        QTRY_COMPARE(page.step(), WireGuardStep::Review);
        app.changePolicy({{u"home_tunnels"_s, QJsonArray()}});
        page.save();
        QTRY_VERIFY(page.errorText().startsWith(u"This was also changed somewhere else."_s));
        QCOMPARE(page.step(), WireGuardStep::Review);
        QVERIFY(page.canSave());
        page.save();
        QTRY_COMPARE(page.step(), WireGuardStep::Tunnel);
    }

    void readsAFileOrAPictureOfACode_data() {
        QTest::addColumn<QByteArray>("format");
        QTest::newRow("configuration") << QByteArray();
        QTest::newRow("PNG") << "png"_ba;
        QTest::newRow("JPEG") << "jpeg"_ba;
    }

    void readsAFileOrAPictureOfACode() {
        QFETCH(QByteArray, format);
        const PortalOnBus portal;
        const QString path = m_folder.filePath(u"tunnel"_s);
        if (format.isEmpty()) {
            QFile file(path);
            QVERIFY(file.open(QIODevice::WriteOnly) && file.write(configuration) > 0);
        } else if (format == "png") {
            // The background of the code is transparent.
            QVERIFY(qrCode(configuration).save(path, "png"));
        } else {
            // Larger than what is searched, as in a photo.
            const QImage code = qrCode(configuration).scaledToWidth(1000);
            QImage photo(2400, 1800, QImage::Format_RGB32);
            photo.fill(Qt::lightGray);
            QPainter painter(&photo);
            painter.fillRect(600, 300, 1200, 1200, Qt::white);
            painter.drawImage(700, 400, code);
            painter.end();
            QVERIFY(photo.save(path, "jpeg"));
        }
        SessionForTests app(u"logged-in"_s);
        app::WireGuardController page(app.session);
        // Closing the dialog changes nothing.
        page.chooseFile();
        QVERIFY(!page.canImport());
        QTRY_VERIFY(page.canImport());
        QCOMPARE(page.step(), WireGuardStep::Choices);

        portal.portal->file = path;
        page.chooseFile();
        QTRY_COMPARE(page.step(), WireGuardStep::Review);
        QCOMPARE(page.review().addresses, u"10.9.0.2/32"_s);
    }

    void saysWhyAFileCouldNotBeRead() {
        const PortalOnBus portal;
        portal.portal->file = m_folder.path();
        SessionForTests app(u"logged-in"_s);
        app::WireGuardController page(app.session);
        page.chooseFile();
        QTRY_COMPARE(page.step(), WireGuardStep::File);
        QCOMPARE(page.errorText(), u"This file can’t be opened."_s);
        const QString path = m_folder.filePath(u"empty.png"_s);
        QImage picture(50, 50, QImage::Format_RGB32);
        picture.fill(Qt::white);
        QVERIFY(picture.save(path));
        portal.portal->file = path;
        QVERIFY(page.canSave());
        page.save(); // "Choose another file"
        QTRY_VERIFY(!page.isReading() && page.canImport());
        QTRY_COMPARE(page.errorText(), u"There is no QR code in this picture."_s);
        QCOMPARE(page.step(), WireGuardStep::File);
        page.cancel();
        QCOMPARE(page.step(), WireGuardStep::Choices);
        QVERIFY(!app.service.takeCalls().contains(u"ConfirmHomeImport"_s));
    }

    void asksThePageForADialogWithoutAPortal() {
        SessionForTests app(u"logged-in"_s);
        app::WireGuardController page(app.session);
        QSignalSpy needed(&page, &app::WireGuardController::fileDialogNeeded);
        page.chooseFile();
        QTRY_COMPARE(needed.size(), 1);
        page.cancelFileDialog();
        QVERIFY(page.canImport());
        QFile file(m_folder.filePath(u"tunnel.conf"_s));
        QVERIFY(file.open(QIODevice::WriteOnly) && file.write(configuration) > 0);
        file.close();
        page.takeFile(QUrl::fromLocalFile(file.fileName()));
        QTRY_COMPARE(page.step(), WireGuardStep::Review);
    }

    void opensNoDialogForAnImportThatWasCancelled() {
        SessionForTests app(u"logged-in"_s);
        app::WireGuardController page(app.session);
        QSignalSpy needed(&page, &app::WireGuardController::fileDialogNeeded);
        page.chooseFile();
        QVERIFY(!page.canImport());
        page.cancel();
        QTRY_VERIFY(page.canImport());
        QCOMPARE(needed.size(), 0);
    }

    void overwritesWhatWasSent() {
        SessionForTests app(u"logged-in"_s);
        auto secret = std::make_unique<networks::SecretBytes>(configuration);
        // As in the message to the service.
        const QByteArray shared = secret->bytes();
        auto answer = app.session.networkCalls.previewImport(*secret);
        secret.reset();
        QCOMPARE(shared, configuration);
        QVERIFY(waitFor(answer));
        answer = {};
        QTRY_COMPARE(shared, QByteArray(configuration.size(), '\0'));
    }

    void showsAndSwitchesTheTunnel() {
        SessionForTests app(u"tunnel-paused"_s);
        app::WireGuardController page(app.session);
        QCOMPARE(page.step(), WireGuardStep::Tunnel);
        QCOMPARE(page.tunnel().status, u"Paused on Burrow"_s);
        QVERIFY(page.tunnel().isPaused);
        page.setThroughMullvad(true);
        QTRY_VERIFY(page.tunnel().throughMullvad);
        page.switchTunnel(false);
        QTRY_VERIFY(!page.tunnel().isOn);
        QCOMPARE(page.tunnel().status, u"Off"_s);
        page.openConditions();
        QCOMPARE(app.route(), Route::WireGuardAutoSwitch);
    }

    void deletesTheTunnel() {
        SessionForTests app(u"tunnel-saved"_s);
        app::WireGuardController page(app.session);
        page.askToDelete();
        QVERIFY(page.asksToDelete());
        page.cancelDeletion();
        page.confirmDeletion();
        QVERIFY(!page.asksToDelete());
        page.askToDelete();
        app.service.holdNext(u"DeleteHomeTunnel"_s);
        page.confirmDeletion();
        waitForCall(app.service, u"DeleteHomeTunnel"_s);
        QVERIFY(page.asksToDelete());
        QVERIFY(!page.tunnel().canDelete);
        app.service.release(u"DeleteHomeTunnel"_s);
        QTRY_VERIFY(!page.asksToDelete());
        QTRY_COMPARE(page.step(), WireGuardStep::Choices);
        QVERIFY(app.policy().tunnels.isEmpty());
    }

    void saysWhyTheTunnelWasNotDeleted() {
        SessionForTests app(u"split-dns"_s);
        app::WireGuardController page(app.session);
        page.askToDelete();
        page.confirmDeletion();
        QTRY_VERIFY(page.deletionError().startsWith(u"Split DNS uses the WireGuard tunnel."_s));
        QVERIFY(page.asksToDelete());
    }

    void asksAgainAboutAnotherTunnel() {
        SessionForTests app(u"tunnel-saved"_s);
        app::WireGuardController page(app.session);
        page.askToDelete();
        app.service.showScene(u"tunnel-replaced"_s);
        QTRY_COMPARE(app.session.service.contact(), service::ServiceState::Contact::Connected);
        const auto before = app.policy().tunnels.first().importId;
        page.confirmDeletion();
        QTRY_VERIFY(page.deletionError().startsWith(u"The WireGuard tunnel or local"_s));
        QCOMPARE(app.policy().tunnels.size(), 1);
        // This only asks the question again.
        page.confirmDeletion();
        QCOMPARE(page.deletionError(), QString());
        QVERIFY(page.asksToDelete());
        page.confirmDeletion();
        QTRY_COMPARE(page.step(), WireGuardStep::Choices);
        QVERIFY(!before.isEmpty());
    }

    void editsTheRanges() {
        SessionForTests app(u"tunnel-saved"_s);
        app.session.navigation.push(Route::WireGuardRanges);
        app::RangesController page(app.session);
        QCOMPARE(page.ranges()->texts(), QStringList{u"10.8.0.0/24"_s});
        QVERIFY(!page.canSave());
        page.ranges()->edit(0, u"10.8.0.0/25"_s);
        QVERIFY(page.canSave());
        // Somebody else is faster.
        app.changePolicy({{u"home_tunnels"_s, QJsonArray()}});
        page.save();
        QTRY_COMPARE(page.errorText(), u"Not saved. The settings from before still apply."_s);
        QCOMPARE(app.route(), Route::WireGuardRanges);
        page.cancel();
        QVERIFY(page.question()->asking());
        page.question()->discard();
        QCOMPARE(app.route(), Route::Main);
    }

    void savesTheRangesAndGoesBack() {
        SessionForTests app(u"tunnel-saved"_s);
        app.session.navigation.push(Route::WireGuardRanges);
        app::RangesController page(app.session);
        page.ranges()->edit(0, u"10.8.0.0/25"_s);
        // Another setting has changed, which doesn't matter.
        app.changePolicy({{u"enabled"_s, true}});
        page.save();
        QVERIFY(page.isSaving());
        // Nobody can leave in the middle of it.
        page.cancel();
        QVERIFY(!page.question()->asking());
        QCOMPARE(app.route(), Route::WireGuardRanges);
        QTRY_COMPARE(app.route(), Route::Main);
        QTRY_COMPARE(app.policy().tunnels.first().routedRanges, QStringList{u"10.8.0.0/25"_s});
        QVERIFY(app.policy().enabled);
    }

    void showsTheDefaultRoutesOfTheTunnelThatTookThePlace() {
        SessionForTests app(u"tunnel-saved"_s);
        app::RangesController page(app.session);
        const auto routes =
            page.metaObject()->property(page.metaObject()->indexOfProperty("defaultRoutes"));
        QVERIFY(routes.hasNotifySignal());
        const QSignalSpy changed(&page, routes.notifySignal());
        QCOMPARE(page.defaultRoutes(), QStringList());
        page.ranges()->edit(0, u"10.8.0.0/25"_s);
        app.changePolicy(
            {{u"home_tunnels"_s,
              QJsonArray{QJsonObject{{u"id"_s, u"b0b28095-1f34-48e9-b432-7844a81d7ca9"_s},
                                     {u"secret_ref"_s, app.policy().tunnels.first().id},
                                     {u"addresses"_s, QJsonArray{u"10.8.0.2/32"_s}},
                                     {u"routed_prefixes"_s, QJsonArray{u"10.8.0.0/24"_s}},
                                     {u"peer_allowed_ips"_s, QJsonArray{u"0.0.0.0/0"_s}},
                                     {u"endpoint_host"_s, u"other.example.net"_s},
                                     {u"endpoint_port"_s, 51820},
                                     {u"peer_public_key"_s, QString::fromLatin1(key)}}}}});
        QCOMPARE(page.defaultRoutes(), QStringList());
        const auto before = changed.size();
        page.save();
        QTRY_COMPARE(page.defaultRoutes(), QStringList{u"0.0.0.0/0"_s});
        QVERIFY(changed.size() > before);
    }

    void leavesAnEditorWithoutATunnel() {
        SessionForTests app(u"logged-in"_s);
        app.session.navigation.push(Route::WireGuardRanges);
        const app::RangesController ranges(app.session);
        QTRY_COMPARE(app.route(), Route::Main);
        app.session.navigation.push(Route::WireGuardAutoSwitch);
        app::AutoSwitchController conditions(app.session);
        conditions.setEnabled(true);
        QTRY_COMPARE(app.route(), Route::Main);
    }

    void editsTheConditions() {
        SessionForTests app(u"tunnel-connected"_s);
        app.session.navigation.push(Route::WireGuardAutoSwitch);
        app::AutoSwitchController page(app.session);
        page.setEnabled(true);
        QCOMPARE(page.errorText(), u"Add a group."_s);
        QVERIFY(!page.canSave());
        page.chooseMode(networks::ConditionMode::ConnectOnlyOnMatch);
        QSignalSpy added(&page, &app::AutoSwitchController::groupAdded);
        page.addGroup();
        QCOMPARE(added.takeFirst().first(), 0);
        QVERIFY(!page.canSave());
        const auto key = [&page](int row) {
            return page.groups()
                ->index(row, 0)
                .data(page.groups()->roleNames().key("key"))
                .toString();
        };
        page.chooseNetwork(key(0), networks::GroupNetwork::Wifi);
        page.typeWifiName(key(0), u"Shed"_s);
        page.typeRange(key(0), u"172.16.5.9/16"_s);
        page.addCurrentSubnet();
        QCOMPARE(added.takeFirst().first(), 1);
        page.typeRange(key(1), u"nope"_s);
        QCOMPARE(page.errorText(), u"Enter an IP range like 192.168.1.0/24."_s);
        page.removeGroup(key(1));
        QCOMPARE(page.groups()->rowCount(), 1);
        QVERIFY(page.canSave());
        page.save();
        QTRY_COMPARE(app.route(), Route::Main);
        const networks::ConditionGroup named{.network = networks::GroupNetwork::Wifi,
                                             .wifiName = u"53686564"_s,
                                             .range = u"172.16.0.0/16"_s};
        QTRY_COMPARE(app.policy().tunnels.first().conditions,
                     (networks::Conditions{.enabled = true,
                                           .mode = networks::ConditionMode::ConnectOnlyOnMatch,
                                           .groups = {named}}));
    }

    void offersNothingThatAnOldServiceCanNotDo() {
        SessionForTests app(u"old-service"_s);
        app::WireGuardController page(app.session);
        QCOMPARE(page.step(), WireGuardStep::Choices);
        QVERIFY(!page.canImport());
        QCOMPARE(page.note(), u"This is not available in this version yet."_s);
    }

private:
    QTemporaryDir m_folder;
};

QTEST_MAIN(WireGuardPagesTest)
#include "tst_wireguard-pages.moc"
