// SPDX-License-Identifier: GPL-3.0-or-later
// What is seen on a page and what a screen reader is told about it.
#include "every-route.h"
#include "hearing.h"
#include "network-app.h"

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

// What the window has open, as a screen reader gets to know it.
QStringList dialogs(AppForTests &app) {
    QStringList found;
    const auto look = [&found](const auto &again, QAccessibleInterface *node) -> void {
        if (!node || node->state().invisible)
            return;
        if (node->role() == QAccessible::Dialog)
            found << node->text(QAccessible::Name);
        for (int i = 0; i < node->childCount(); ++i)
            again(again, node->child(i));
    };
    look(look, QAccessible::queryAccessibleInterface(&app.window));
    return found;
}

} // namespace

class ScreenReaderTest : public QObject {
    Q_OBJECT

private slots:
    void tellsWordsFromPartsOfWords() {
        QVERIFY(saysWords(u"Mullvad, connected to Sweden"_s, u"Connected"_s));
        QVERIFY(!saysWords(u"Disconnected"_s, u"Connected"_s));
        QVERIFY(saysWords(u"Disconnected or connected"_s, u"Connected"_s));
        QVERIFY(!saysWords(u"10 ms"_s, u"0 ms"_s));
        QVERIFY(saysWords(u"What (really)?"_s, u"(really)?"_s));
        QVERIFY(!saysWords(QString(), u"Connected"_s));
    }

    void tellsEveryTextOnce_data() {
        QTest::addColumn<QString>("scene");
        for (const char *scene : {"both-connected", "logged-out", "out-of-time", "tunnel-failed",
                                  "split-dns-needs-attention"})
            QTest::newRow(scene) << QString::fromLatin1(scene);
    }

    // Whoever listens learns what others see, and nothing twice.
    void tellsEveryTextOnce() {
        QFETCH(const QString, scene);
        AppForTests app({.scene = scene, .apps = oneApp()});
        QStringList problems;
        for (const auto route : allPages()) {
            if (!openPage(app, route))
                continue;
            settledTexts(app);
            for (const auto &text : unheardTexts(app.window))
                problems << nameOf(route) + u" doesn't tell: "_s + text;
            for (const auto &text : textsHeardTwice(app.window))
                problems << nameOf(route) + u" tells twice: "_s + text;
        }
        QVERIFY2(problems.isEmpty(), qPrintable(problems.join(u'\n')));
    }

    void readsAPageThatOpensOnlyByItsTitle() {
        NetworkApp app(u"rules"_s);
        app.takeAnnouncements();
        app.open(Route::LocalNetworkSharing);
        QTest::qWait(50);
        QCOMPARE(app.takeAnnouncements().join(u'|'), u"Local network sharing, View loaded"_s);
    }

    void readsAnErrorWhenItComes() {
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkSharing);
        app.push(u"Add rule"_s);
        app.waitFor(u"Save rule"_s);
        app.enter(u"Local range"_s, u"192.168.300.0/24"_s);
        app.takeAnnouncements();
        app.push(u"Save rule"_s);
        QTRY_VERIFY(!app.errorText().isEmpty());
        QTest::qWait(50);
        QCOMPARE(app.takeAnnouncements().join(u'|'), app.errorText());
    }

    // In an editor that keeps room for each of its errors.
    void readsTheErrorOfAnAccessMethod() {
        AppForTests app;
        app.session.navigation.push(Route::EditApiAccessMethods);
        app.waitFor(u"Server"_s);
        app.fill(u"Name"_s, u"Mine"_s);
        app.takeAnnouncements();
        app.fill(u"Server"_s, u"nonsense"_s);
        QTest::qWait(50);
        QVERIFY(app.takeAnnouncements().contains(u"Please enter a valid IPv4 or IPv6 address."_s));
    }

    // Screen readers read the texts of a dialog that opens. Without a name of its own they would take the item
    // around it for the dialog.
    void aQuestionIsOneDialogWithAName() {
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkSharing);
        QCOMPARE(dialogs(app), QStringList());
        app.push(u"Delete"_s, 1);
        QTRY_VERIFY(!app.dialogText().isEmpty());
        QCOMPARE(dialogs(app), QStringList{u"Delete rule?"_s});
        QCOMPARE(unheardTexts(app.window), QStringList());
    }

    void aMenuIsNoDialog() {
        AppForTests app(u"custom-lists"_s);
        app.session.navigation.push(Route::SelectLocation);
        app.waitFor(u"Open menu for Germany"_s);
        app.click(u"Open menu for Germany"_s);
        app.waitFor(u"Add Germany to Empty"_s);
        QCOMPARE(dialogs(app), QStringList());
    }
};

QTEST_MAIN(ScreenReaderTest)
#include "tst_screen-reader.moc"
