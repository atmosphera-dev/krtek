// SPDX-License-Identifier: GPL-3.0-or-later
// From test/e2e/mocked/launch.
#include "copy-mark.h"
#include "network-app.h"

#include <QClipboard>
#include <QElapsedTimer>
#include <QTemporaryDir>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

const auto cannotContact =
    u"Unable to contact the Krtek system service. Your connection may not be secure. Choose "
    "\"Learn more\" to troubleshoot or report the problem."_s;
const auto isOff = u"Krtek’s system service is off. To turn it on:"_s;
const auto restart = u"sudo systemctl restart krtek-daemon"_s;
const auto failed = u"Krtek’s system service can’t be started. The network can stay "
                    "blocked until it runs again. To see why it fails:"_s;
const auto command = u"sudo systemctl enable --now krtek-daemon.service"_s;
const auto logCommand = u"journalctl --unit krtek-daemon"_s;
const auto resetCommands = u"sudo systemctl disable --now krtek-daemon\n"
                           "sudo /opt/Krtek/resources/krtek-setup reset-firewall"_s;

void copyNext(AppForTests &app, const QString &text) {
    QVERIFY(app.has(text, QAccessible::StaticText));
    app.press(Qt::Key_Tab);
    QTRY_COMPARE(app.focusName(), text);
    app.press(Qt::Key_A, Qt::ControlModifier);
    app.press(Qt::Key_C, Qt::ControlModifier);
    QCOMPARE(QGuiApplication::clipboard()->text(), text);
    // The button beside it does the same.
    QGuiApplication::clipboard()->setText(u"something else"_s);
    app.press(Qt::Key_Tab);
    QTRY_COMPARE(app.focusName(), u"Copy"_s);
    app.press(Qt::Key_Return);
    QCOMPARE(QGuiApplication::clipboard()->text(), text);
}

// Of all boxes, from top to bottom.
QList<QQuickItem *> copyButtons(AppForTests &app) {
    app.window.grabWindow();
    auto buttons = app.items(u"IconButton"_s);
    buttons.removeIf(
        [](const QQuickItem *button) { return button->property("text").toString() != u"Copy"_s; });
    return buttons;
}

bool saysCopied(QQuickItem *button) {
    return button->property("iconName").toString() == u"check"_s;
}

// Everything in the window that can be seen, also what has only its space.
QHash<const QQuickItem *, QRectF> places(QQuickItem *from) {
    QHash<const QQuickItem *, QRectF> all;
    for (auto *item : from->childItems()) {
        if (!item->isVisible())
            continue;
        all.insert(item, item->mapRectToScene(QRectF({}, item->size())));
        all.insert(places(item));
    }
    return all;
}

} // namespace

class LaunchTest : public QObject {
    Q_OBJECT

private slots:
    void waitsForTheService() {
        AppForTests app({.startService = false});
        QCOMPARE(app.route(), Route::Launch);
        QVERIFY(app.has(u"Connecting to Krtek system service..."_s));
        QVERIFY(app.has(cannotContact));
        QVERIFY(!app.has(isOff));
        // Settings work without the service, the account doesn't.
        QVERIFY(!app.isEnabled(u"Log in"_s));
        QCOMPARE(app.item(u"headline"_s)->property("text").toString(), QString());
        app.click(u"Settings"_s);
        QTRY_COMPARE(app.route(), Route::Settings);
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.route(), Route::Launch);
        app.service.start();
        QTRY_COMPARE_WITH_TIMEOUT(app.route(), Route::Main, 20'000);
        QVERIFY(app.isEnabled(u"Account settings"_s));
    }

    void saysHowToTurnTheServiceOn() {
        AppForTests app(
            {.startService = false, .serviceCommand = {u"echo"_s, u"ActiveState=inactive"_s}});
        QTRY_VERIFY(app.has(isOff, QAccessible::AlertMessage));
        QVERIFY(app.has(command));
        QVERIFY(!app.has(cannotContact));
        QVERIFY(!app.has(u"Learn more"_s));
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), u"Settings"_s);
        copyNext(app, command);
    }

    void saysHowToGetOnlineWithoutAServiceThatFails() {
        AppForTests app(
            {.startService = false, .serviceCommand = {u"echo"_s, u"ActiveState=failed"_s}});
        QTRY_VERIFY(app.has(failed, QAccessible::AlertMessage));
        QVERIFY(app.has(logCommand));
        QVERIFY(app.has(u"To get back online without Krtek:"_s));
        QVERIFY(app.has(resetCommands));
        QVERIFY(!app.has(isOff));
        QVERIFY(!app.has(cannotContact));
        QVERIFY(app.has(u"Learn more"_s));
    }

    void copiesTheCommandsWithTheKeyboard() {
        AppForTests app(
            {.startService = false, .serviceCommand = {u"echo"_s, u"ActiveState=failed"_s}});
        app.resize({640, 480});
        app.waitFor(logCommand);
        QVERIFY(app.has(u"Connecting to Krtek system service..."_s, QAccessible::AlertMessage));
        QVERIFY(!app.items(u"ScrollArea"_s).isEmpty());
        auto *area = app.items(u"ScrollArea"_s).last();
        auto *help = app.control(u"Learn more"_s, QAccessible::Button);
        const auto position = help->mapRectToScene(help->boundingRect());
        auto *reset = app.control(resetCommands);
        QVERIFY(position.top() > reset->mapToScene(QPointF(0, reset->height())).y());
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), u"Settings"_s);
        copyNext(app, logCommand);
        copyNext(app, resetCommands);
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), u"Learn more"_s);
        app.press(Qt::Key_Return);
        app.waitFor(u"Restarting your computer"_s);
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.focusName(), u"Learn more"_s);

        // The replacement commands may include long paths with no word breaks.
        const QString line = u"command /"_s + QString(420, u'x');
        for (int count : {1, 2, 3}) {
            const auto text = QStringList(count, line).join(u'\n');
            QVERIFY(reset->setProperty("text", text));
            QTRY_VERIFY(area->property("overflows").toBool());
            QVERIFY(reset->property("contentWidth").toReal() <= reset->width() + 1);
            QCOMPARE(help->mapRectToScene(help->boundingRect()), position);
            app.press(Qt::Key_PageDown);
            QVERIFY(area->property("contentY").toReal() > 0);
            app.press(Qt::Key_PageUp);
            app.press(Qt::Key_Backtab, Qt::ShiftModifier);
            QTRY_COMPARE(app.focusName(), u"Copy"_s);
            app.press(Qt::Key_Backtab, Qt::ShiftModifier);
            QTRY_COMPARE(app.focusName(), text);
            app.press(Qt::Key_A, Qt::ControlModifier);
            app.press(Qt::Key_C, Qt::ControlModifier);
            QCOMPARE(QGuiApplication::clipboard()->text(), text);
            app.press(Qt::Key_Tab);
            QCOMPARE(app.focusName(), u"Copy"_s);
            app.press(Qt::Key_Tab);
            QCOMPARE(app.focusName(), u"Learn more"_s);
        }
    }

    void copiesTheCommandsWithTheMouse_data() {
        QTest::addColumn<QString>("language");
        QTest::addColumn<QString>("state");
        for (const auto &language : {u"system"_s, u"de"_s, u"ja"_s}) {
            for (const auto &state : {u"inactive"_s, u"failed"_s})
                QTest::addRow("%s, %s", qPrintable(state), qPrintable(language))
                    << language << state;
        }
    }
    void copiesTheCommandsWithTheMouse() {
        QFETCH(QString, language);
        QFETCH(QString, state);
        AppForTests app(
            {.startService = false, .serviceCommand = {u"echo"_s, u"ActiveState="_s + state}});
        const bool isOnlyOff = state == u"inactive"_s;
        const auto commands =
            isOnlyOff ? QStringList{command} : QStringList{logCommand, resetCommands};
        app.waitFor(commands.last());
        for (const auto &size : bothSizes) {
            app.resize(size);
            QTRY_VERIFY(std::ranges::none_of(copyButtons(app), saysCopied));
            // The way to it is by its English name.
            const auto buttons = copyButtons(app);
            QCOMPARE(buttons.size(), commands.size());
            app.preferences.change([&](auto &values) { values.preferredLocale = language; });
            app.window.grabWindow();
            const auto before = places(app.window.contentItem());
            for (qsizetype i = 0; i < buttons.size(); ++i) {
                auto *spoken = QAccessible::queryAccessibleInterface(buttons[i]);
                QCOMPARE(spoken->text(QAccessible::Description), commands[i]);
                app.takeAnnouncements();
                app.click(buttons[i]);
                QCOMPARE(QGuiApplication::clipboard()->text(), commands[i]);
                QVERIFY(saysCopied(buttons[i]));
                // Again, while it still says so.
                app.click(buttons[i]);
                const auto announced = app.takeAnnouncements();
                QVERIFY2(announced.count(app.catalog.text(translatable("", "Copied"))) == 1,
                         qPrintable(announced.join(u'|')));
                app.window.grabWindow();
                QCOMPARE(places(app.window.contentItem()), before);
            }
            app.preferences.change([](auto &values) { values.preferredLocale = u"system"_s; });
        }
    }

    void keepsWhatWasCopiedWhenTheServiceComes() {
        AppForTests app(
            {.startService = false, .serviceCommand = {u"echo"_s, u"ActiveState=inactive"_s}});
        app.waitFor(command);
        QVERIFY(!app.has(u"Copied"_s));
        app.click(u"Copy"_s);
        QVERIFY(app.has(u"Copied"_s, QAccessible::StaticText));
        app.service.start();
        QTRY_COMPARE_WITH_TIMEOUT(app.route(), Route::Main, 20'000);
        QTRY_VERIFY(!app.has(command));
        QCOMPARE(QGuiApplication::clipboard()->text(), command);
    }

    void saysOnlyForAMomentThatItHasCopied() {
        app::CopyMark mark;
        QVERIFY(!mark.isCopied());
        mark.copy(u"a"_s);
        QTest::qWait(1000);
        mark.copy(u"b"_s);
        QElapsedTimer sinceTheSecond;
        sinceTheSecond.start();
        QCOMPARE(QGuiApplication::clipboard()->text(), u"b"_s);
        QTRY_VERIFY(!mark.isCopied());
        // The time has started anew.
        QCOMPARE_GT(sinceTheSecond.elapsed(), 1500);
        mark.copy(u"c"_s);
        mark.forget();
        QVERIFY(!mark.isCopied());
        QCOMPARE(QGuiApplication::clipboard()->text(), u"c"_s);
    }

    // systemd gives up only after some time.
    void noticesLaterThatTheServiceFails() {
        const QTemporaryDir folder;
        const QString file = folder.filePath(u"state"_s);
        const auto write = [&file](const QByteArray &state) {
            QFile out(file);
            QVERIFY(out.open(QIODevice::WriteOnly) && out.write(state) == state.size());
        };
        write("ActiveState=activating\nNRestarts=1\n");
        AppForTests app({.startService = false, .serviceCommand = {u"cat"_s, file}});
        QTest::qWait(100);
        QVERIFY(app.has(cannotContact));
        auto *help = app.control(u"Learn more"_s, QAccessible::Button);
        const auto position = help->mapRectToScene(help->boundingRect());
        write("ActiveState=failed\nNRestarts=5\n");
        QTRY_VERIFY_WITH_TIMEOUT(app.has(u"To get back online without Krtek:"_s), 20'000);
        QVERIFY(QTest::qWaitFor([&] { return app.takeAnnouncements().contains(failed); }));
        QCOMPARE(help->mapRectToScene(help->boundingRect()), position);
    }

    void doesNotCallAServiceThatStartsTurnedOff() {
        AppForTests starting(
            {.startService = false, .serviceCommand = {u"echo"_s, u"ActiveState=activating"_s}});
        QTest::qWait(100);
        QVERIFY(starting.has(cannotContact));
        AppForTests app({.startService = false, .serviceCommand = {u"/no/such/program"_s}});
        QTest::qWait(100);
        QVERIFY(app.has(cannotContact));
    }

    void comesBackWhenTheServiceIsLost() {
        AppForTests app(u"connected"_s);
        app.click(u"Connection details"_s);
        QTRY_COMPARE(app.route(), Route::ConnectionDetails);
        app.service.kill();
        QTRY_COMPARE(app.route(), Route::Launch);
        QCOMPARE(app.item(u"headline"_s)->property("text").toString(), QString());
        QVERIFY(!app.isEnabled(u"Account settings"_s));
        app.service.start();
        QTRY_COMPARE_WITH_TIMEOUT(app.route(), Route::Main, 20'000);
    }

    // As one that hangs: its connections stay open.
    void doesNotShowAnOldStateWhenTheServiceStopsAnswering() {
        AppForTests app({.scene = u"connected"_s, .isImpatient = true});
        QCOMPARE(app.route(), Route::Main);
        app.service.control(u"freeze"_s);
        QTRY_COMPARE_WITH_TIMEOUT(app.route(), Route::Launch, 20'000);
        QCOMPARE(app.item(u"headline"_s)->property("text").toString(), QString());
        QVERIFY(app.has(cannotContact));
        QVERIFY(app.has(restart));
        QVERIFY(app.has(u"Learn more"_s));
        app.service.control(u"thaw"_s);
        QTRY_COMPARE_WITH_TIMEOUT(app.route(), Route::Main, 20'000);
    }

    void saysHowToRestartAServiceThatHangsFromTheStart() {
        AppForTests app({.startService = false, .isImpatient = true});
        QVERIFY(!app.has(restart));
        app.service.start();
        app.service.control(u"freeze"_s);
        QTRY_VERIFY_WITH_TIMEOUT(app.has(restart), 20'000);
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), u"Settings"_s);
        copyNext(app, restart);
        // Nobody is there any more.
        app.service.kill();
        QTRY_VERIFY_WITH_TIMEOUT(!app.has(restart), 20'000);
    }

    // The first page needs more answers than the one that shows that the service is back.
    void doesNotNameTheRestartAnyMoreWhenTheServiceIsBack() {
        AppForTests app({.startService = false, .isImpatient = true});
        app.service.start();
        app.service.holdNext(u"GetSettings"_s, 1000);
        app.service.control(u"freeze"_s);
        QTRY_VERIFY_WITH_TIMEOUT(app.has(restart), 20'000);
        app.service.control(u"thaw"_s);
        QTRY_VERIFY_WITH_TIMEOUT(!app.has(restart), 20'000);
        QCOMPARE(app.route(), Route::Launch);
        QVERIFY(app.has(cannotContact));
    }

    void explainsWhatToTry() {
        AppForTests app({.startService = false});
        app.click(u"Learn more"_s);
        QTRY_VERIFY(app.has(u"Restarting the Krtek background process"_s));
        QVERIFY(app.has(u"Disabling third party antivirus software"_s));
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(u"Restarting your computer"_s));
        QCOMPARE(app.focusName(), u"Learn more"_s);
        app.press(Qt::Key_Return);
        QTRY_VERIFY(app.has(u"Report a problem"_s));
        app.click(u"Report a problem"_s);
        QTRY_COMPARE(app.route(), Route::ProblemReport);
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.route(), Route::Launch);
    }
};

QTEST_MAIN(LaunchTest)
#include "tst_launch.moc"
