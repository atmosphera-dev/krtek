// SPDX-License-Identifier: GPL-3.0-or-later
// "Server IP override", with the import of a text and a file.
#include "file-portal.h"
#include "page-steps.h"

#include <QTemporaryDir>

#include <algorithm>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

const auto viaText = u"Import via text"_s;
const auto file = u"Import file"_s;
const auto clearAll = u"Clear all overrides"_s;
const auto none = u"NO OVERRIDES IMPORTED"_s;
const auto active = u"OVERRIDES ACTIVE"_s;
const auto successful = u"IMPORT SUCCESSFUL"_s;
const auto addresses = u"{ \"relay_overrides\": [] }"_s;

void openOverrides(AppForTests &app) {
    openSettings(app);
    openRow(app, u"Mullvad settings"_s, Route::VpnSettings);
    openRow(app, u"Server IP override"_s, Route::SettingsImport);
}

void openText(AppForTests &app) {
    app.click(viaText);
    waitForPage(app, Route::SettingsTextImport);
}

QString writtenText(AppForTests &app) {
    return app.control(viaText, QAccessible::EditableText)->property("text").toString();
}

bool hasOverrides(AppForTests &app) {
    return !app.session.service.settings().relayOverrides.isEmpty();
}

QRectF placeOf(AppForTests &app, const QString &name) {
    const auto *item = app.control(name, QAccessible::Button);
    return item->mapRectToScene(item->boundingRect());
}

} // namespace

class OverridesTest : public QObject {
    Q_OBJECT

private slots:
    void keepsTheResultBesideItsIcon() {
        const PortalOnBus portal;
        AppForTests app(u"overrides"_s);
        app.resize({640, 480});
        openOverrides(app);
        const auto places = [&] {
            return QList{placeOf(app, viaText), placeOf(app, file), placeOf(app, clearAll)};
        };
        const auto initial = places();
        const auto checkResult = [&](const QString &name, const QString &glyph) {
            const auto *result = app.control(name, QAccessible::StaticText);
            const auto items = app.items(u"QQuickItem"_s);
            const auto icon = std::ranges::find_if(items, [&](const QQuickItem *item) {
                return result->isAncestorOf(item) && item->property("glyph").toString() == glyph &&
                       item->isVisible() && item->property("size").isValid();
            });
            QVERIFY(icon != items.end());
            const auto rect = (*icon)->mapRectToItem(result, (*icon)->boundingRect());
            QVERIFY(qAbs(rect.center().y() - result->height() / 2) <= 0.5);
            for (auto *item : items) {
                if (result->isAncestorOf(item) && item->property("paintedWidth").isValid() &&
                    item->isVisible()) {
                    QVERIFY(item->mapToItem(result, QPointF()).x() > rect.right());
                    QVERIFY(item->property("paintedWidth").toReal() <= item->width() + 1);
                }
            }
            QCOMPARE(places(), initial);
        };
        checkResult(active, u"check"_s);
        const auto longName = u"<b>"_s + QString(160, u'x') + u".json"_s;
        portal.portal->file = m_folder.filePath(longName);
        app.control(viaText, QAccessible::Button)->forceActiveFocus(Qt::TabFocusReason);
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), file);
        app.press(Qt::Key_Space);
        app.waitFor(none);
        QCOMPARE(app.description(none, QAccessible::StaticText),
                 u"Import of file "_s + longName + u" was unsuccessful, please try again."_s);
        QTRY_VERIFY(app.control(none)->height() > 100);
        checkResult(none, u"error"_s);
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), clearAll);
        app.press(Qt::Key_Space);
        app.waitFor(u"Clear"_s);
        QCOMPARE(app.focusName(), u"Cancel"_s);
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(u"Cancel"_s));
        QCOMPARE(places(), initial);
    }

    void importsAText() {
        AppForTests app;
        openOverrides(app);
        QVERIFY(app.has(none));
        QVERIFY(!app.isEnabled(clearAll));
        const QList places{placeOf(app, viaText), placeOf(app, file), placeOf(app, clearAll)};
        openText(app);
        QCOMPARE(app.focusName(), viaText);
        app.fill(viaText, addresses);
        app.service.takeCalls();
        app.click(u"Save"_s);
        waitForPage(app, Route::SettingsImport);
        app.waitFor(successful);
        QCOMPARE(app.description(successful),
                 u"Import of text was successful, overrides are now active."_s);
        QVERIFY(
            app.takeAnnouncements().contains(successful + u", "_s + app.description(successful)));
        QCOMPARE(app.service.takeCalls().count(u"ApplyJsonSettings"_s), 1);
        QTRY_VERIFY(hasOverrides(app));
        QVERIFY(app.isEnabled(clearAll));
        QCOMPARE((QList{placeOf(app, viaText), placeOf(app, file), placeOf(app, clearAll)}),
                 places);
        // It is done with the text.
        openText(app);
        QCOMPARE(writtenText(app), QString());
        // Nothing was typed, so nothing is imported.
        app.click(u"Save"_s);
        waitForPage(app, Route::SettingsImport);
        QTRY_VERIFY(app.has(active));
        QVERIFY(!app.service.takeCalls().contains(u"ApplyJsonSettings"_s));
    }

    void emptiesThePageWhenALateImportEnds() {
        AppForTests app;
        openOverrides(app);
        openText(app);
        app.fill(viaText, addresses);
        app.service.holdNext(u"ApplyJsonSettings"_s);
        app.click(u"Save"_s);
        waitForPage(app, Route::SettingsImport);
        openText(app);
        QCOMPARE(writtenText(app), addresses);
        app.release(u"ApplyJsonSettings"_s);
        QTRY_COMPARE(writtenText(app), QString());
    }

    void keepsATextThatIsNotImported() {
        AppForTests app;
        openOverrides(app);
        openText(app);
        app.fill(viaText, u"nonsense"_s);
        goBack(app, Route::SettingsImport);
        QVERIFY(app.has(none));
        QVERIFY(!app.service.takeCalls().contains(u"ApplyJsonSettings"_s));
        // Also when the user leaves by another way.
        openText(app);
        QCOMPARE(writtenText(app), u"nonsense"_s);
        app.click(u"Settings"_s, QAccessible::Button);
        waitForPage(app, Route::Settings);
        openRow(app, u"Mullvad settings"_s, Route::VpnSettings);
        openRow(app, u"Server IP override"_s, Route::SettingsImport);
        openText(app);
        QCOMPARE(writtenText(app), u"nonsense"_s);
        app.click(u"Save"_s);
        waitForPage(app, Route::SettingsImport);
        app.waitFor(u"NO OVERRIDES IMPORTED"_s);
        QTRY_COMPARE(app.description(none),
                     u"Import of text was unsuccessful, please try again."_s);
        openText(app);
        QCOMPARE(writtenText(app), u"nonsense"_s);
    }

    void importsAFile() {
        const PortalOnBus portal;
        AppForTests app;
        openOverrides(app);
        // The dialog was closed without a file.
        app.click(file);
        QTRY_VERIFY(!app.session.fileChooser.isOpen());
        QCOMPARE(app.description(none), QString());
        QVERIFY(!app.service.takeCalls().contains(u"ApplyJsonSettings"_s));

        const auto choose = [&](const QString &name, const QByteArray &content) {
            QFile written(m_folder.filePath(name));
            if (!written.open(QFile::WriteOnly) || written.write(content) != content.size())
                qFatal("The file can't be written");
            written.close();
            portal.portal->file = written.fileName();
            app.click(file);
        };
        choose(u"broken.json"_s, "nonsense");
        QTRY_COMPARE(app.description(none),
                     u"Import of file broken.json was unsuccessful, please try again."_s);
        portal.portal->file = m_folder.filePath(u"missing.json"_s);
        app.click(file);
        QTRY_COMPARE(app.description(none),
                     u"Import of file missing.json was unsuccessful, please try again."_s);
        choose(u"good.json"_s, addresses.toUtf8());
        app.waitFor(successful);
        QCOMPARE(app.description(successful),
                 u"Import of file good.json was successful, overrides are now active."_s);
        // The result belongs to this visit of the page.
        goBack(app, Route::VpnSettings);
        openRow(app, u"Server IP override"_s, Route::SettingsImport);
        QVERIFY(app.has(active));
    }

    void opensItsOwnDialogWithoutAPortal() {
        AppForTests app;
        openOverrides(app);
        app.click(file);
        const auto loaders = app.items(u"QQuickLoader"_s);
        const auto loader = std::ranges::find(loaders, u"own-file-dialog"_s, &QObject::objectName);
        QVERIFY(loader != loaders.end());
        QObject *dialog = nullptr;
        QTRY_VERIFY((dialog = (*loader)->property("item").value<QObject *>()));
        QVERIFY(dialog->property("visible").toBool());
        QMetaObject::invokeMethod(dialog, "close");
    }

    void theResultGoesAway() {
        AppForTests app({.importResultTime = std::chrono::milliseconds(1)});
        openOverrides(app);
        openText(app);
        app.fill(viaText, addresses);
        app.click(u"Save"_s);
        waitForPage(app, Route::SettingsImport);
        app.waitFor(active);
        QCOMPARE(app.description(active), QString());
    }

    void asksBeforeItClears() {
        AppForTests app(u"overrides"_s);
        openOverrides(app);
        QVERIFY(app.has(active));
        app.click(clearAll);
        app.waitFor(u"Clear"_s);
        QCOMPARE(app.focusName(), u"Cancel"_s);
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(u"Clear"_s));
        QCOMPARE(app.route(), Route::SettingsImport);
        QVERIFY(hasOverrides(app));
        app.click(clearAll);
        app.waitFor(u"Clear"_s);
        app.click(u"Clear"_s);
        app.waitFor(none);
        QVERIFY(!hasOverrides(app));
        QTRY_VERIFY(!app.isEnabled(clearAll));
        QTRY_VERIFY(!app.has(u"Cancel"_s));
    }

    void explainsItself() {
        AppForTests app;
        openOverrides(app);
        app.click(u"More information"_s);
        app.waitFor(
            u"If you are having issues connecting to VPN servers, please contact Mullvad's support."_s);
        QVERIFY(app.has(u"Server IP override"_s, QAccessible::Dialog));
    }

private:
    const QTemporaryDir m_folder;
};

QTEST_MAIN(OverridesTest)
#include "tst_overrides.moc"
