// SPDX-License-Identifier: GPL-3.0-or-later
// A report about a problem, and the page about a newer version. The cases of problem-report.spec.ts.
#include "app-for-tests.h"
#include "apps-for-tests.h"

#include <QClipboard>
#include <QGuiApplication>
#include <QUrlQuery>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

const QString message = u"The mole is stuck & needs help"_s;
const QString messageField = u"What happened?"_s;
const QString title = u"Report a problem"_s;
const QString reviewButton = u"Review issue"_s;
const QString logsButton = u"View app logs"_s;
const QString oldVersion =
    u"You are using an old version of the app. Please upgrade and see if the "
    "problem still exists before sending a report."_s;
const QUrl releases(u"https://github.com/atmosphera-dev/krtek/releases"_s);

void open(AppForTests &app, Route route) {
    app.session.navigation.push(route);
    QTRY_VERIFY(app.route() == route && app.items(u"Page"_s).size() == 1);
}

void click(AppForTests &app, const QString &name) {
    app.waitFor(name);
    app.click(name, QAccessible::Button);
}

QString textOf(AppForTests &app, const QString &field) {
    return app.control(field, QAccessible::EditableText)->property("text").toString();
}

// With the notice, so that the app knows about it.
void waitForUpdate(AppForTests &app) {
    app.waitFor(u"UPDATE AVAILABLE"_s);
}

bool isReviewing(AppForTests &app) {
    return app.has(title, QAccessible::EditableText);
}

void review(AppForTests &app, const QString &text) {
    app.fill(messageField, text);
    click(app, reviewButton);
    QTRY_VERIFY(isReviewing(app));
}

} // namespace

class ProblemReportTest : public QObject {
    Q_OBJECT

private slots:
    void needsAMessage() {
        AppForTests app;
        open(app, Route::ProblemReport);
        QVERIFY(!app.isEnabled(reviewButton));
        app.fill(messageField, u"  "_s);
        QVERIFY(!app.isEnabled(reviewButton));
        app.type(u"x"_s);
        QVERIFY(app.isEnabled(reviewButton));
    }

    void opensExactlyTheReviewedText() {
        AppForTests app;
        open(app, Route::ProblemReport);
        review(app, message);
        const QString reviewed = textOf(app, title);
        QVERIFY(reviewed.startsWith(message + u"\n\nApp version: "_s));
        QVERIFY(reviewed.endsWith(u"\nPlatform: linux"_s));
        // The user reads it and can't change it here.
        app.click(title, QAccessible::EditableText);
        app.type(u"more"_s);
        QCOMPARE(textOf(app, title), reviewed);

        click(app, u"Copy issue text"_s);
        QCOMPARE(QGuiApplication::clipboard()->text(), reviewed);
        QVERIFY(app.openedLinks.isEmpty());
        QCOMPARE(app.description(u"Open GitHub issue"_s), u"Opens externally"_s);
        click(app, u"Open GitHub issue"_s);
        QTRY_COMPARE(app.openedLinks.size(), 1);
        const QUrl link = app.openedLinks.first();
        QCOMPARE(link.adjusted(QUrl::RemoveQuery),
                 QUrl(u"https://github.com/atmosphera-dev/krtek/issues/new"_s));
        QCOMPARE(QUrlQuery(link).queryItemValue(u"body"_s, QUrl::FullyDecoded), reviewed);
        QCOMPARE(QUrlQuery(link).queryItemValue(u"title"_s, QUrl::FullyDecoded), title);
    }

    void letsTheUserPasteALongText() {
        AppForTests app;
        open(app, Route::ProblemReport);
        const QString hint =
            u"Copy the complete text, open GitHub, then paste it into a new issue."_s;
        review(app, message);
        QVERIFY(!app.has(hint));
        click(app, u"Edit message"_s);
        QGuiApplication::clipboard()->setText(u"The mole does not wave. "_s.repeated(200));
        app.click(messageField, QAccessible::EditableText);
        app.press(Qt::Key_V, Qt::ControlModifier);
        click(app, reviewButton);
        app.waitFor(hint);
        click(app, u"Open GitHub issue"_s);
        QTRY_COMPARE(app.openedLinks,
                     QList{QUrl(u"https://github.com/atmosphera-dev/krtek/issues/new"_s)});
        click(app, u"Copy issue text"_s);
        QCOMPARE(QGuiApplication::clipboard()->text(), textOf(app, title));
        QVERIFY(QGuiApplication::clipboard()->text().size() > 4800);
    }

    void keepsTheMessage() {
        AppForTests app;
        open(app, Route::ProblemReport);
        review(app, message);
        click(app, u"Edit message"_s);
        QCOMPARE(textOf(app, messageField), message);
        // Back leaves the review, and then the page.
        for (const auto &goBack :
             {std::function([&] { click(app, u"Back"_s); }),
              std::function([&] { app.press(Qt::Key_Escape); }),
              std::function([&] { app.press(Qt::Key_Left, Qt::AltModifier); })}) {
            click(app, reviewButton);
            QTRY_VERIFY(isReviewing(app));
            QCOMPARE(app.focusName(), title);
            goBack();
            QTRY_VERIFY(!isReviewing(app));
            QCOMPARE(app.route(), Route::ProblemReport);
        }
        click(app, u"Back"_s);
        QTRY_COMPARE(app.route(), Route::Main);
        QTRY_COMPARE(app.items(u"Page"_s).size(), 1);
        open(app, Route::ProblemReport);
        QCOMPARE(textOf(app, messageField), message);
        QVERIFY(app.isEnabled(reviewButton));
    }

    void showsTheLogs() {
        const AppsForTests programs;
        programs.addProgram(u"krtek-problem-report"_s,
                            "echo \"$# $1 $2\" >>\"$APPS_FOR_TESTS/collected\"\n"
                            "while [ -e \"$APPS_FOR_TESTS/wait\" ]; do sleep 0.05; done\n"
                            "cat \"$APPS_FOR_TESTS/logs\" >\"$3\"\n");
        programs.add(u"wait"_s, " ");
        AppForTests app;
        const auto number = app.session.account.savedNumber().toLatin1();
        QVERIFY(!number.isEmpty());
        programs.add(u"logs"_s, "Logged in as " + number + '\n');
        open(app, Route::ProblemReport);
        app.fill(messageField, message);
        click(app, logsButton);
        QVERIFY(!app.isEnabled(logsButton));
        QVERIFY(!app.isEnabled(reviewButton));
        QFile::remove(programs.path(u"wait"_s));
        QTRY_VERIFY(app.isEnabled(logsButton));
        QVERIFY(app.isEnabled(reviewButton));
        QCOMPARE(app.openedLinks.size(), 1);
        QFile file(app.openedLinks.first().toLocalFile());
        QVERIFY(file.open(QFile::ReadOnly));
        QCOMPARE(file.readAll(), "Logged in as [REDACTED]\n");
        // The same file again.
        click(app, logsButton);
        QCOMPARE(app.openedLinks.size(), 2);
        QCOMPARE(app.openedLinks[1], app.openedLinks[0]);
        // Once, and without the number of the account.
        QCOMPARE(programs.read(u"collected"_s), "3 collect --output\n");
    }

    // X-13: the old app says nothing.
    void saysWhenThereAreNoLogs() {
        const AppsForTests programs;
        programs.addProgram(u"krtek-problem-report"_s, "exit 1\n");
        AppForTests app;
        open(app, Route::ProblemReport);
        QTest::ignoreMessage(QtWarningMsg, "The logs can't be collected: ");
        click(app, logsButton);
        const QString failure = u"Unknown error"_s;
        app.waitFor(failure);
        QVERIFY(app.openedLinks.isEmpty());
        click(app, u"Close"_s);
        QTRY_VERIFY(!app.has(failure));
        QCOMPARE(app.focusName(), logsButton);
        // The next time it can work.
        programs.addProgram(u"krtek-problem-report"_s, "echo Logs >\"$3\"\n");
        click(app, logsButton);
        QTRY_COMPARE(app.openedLinks.size(), 1);
        QVERIFY(!app.has(failure));
    }

    void offersANewVersionFirst() {
        AppForTests app(u"upgrade-available"_s);
        waitForUpdate(app);
        open(app, Route::ProblemReport);
        app.waitFor(oldVersion);
        QTRY_COMPARE(app.focusName(), u"Update app"_s);
        QCOMPARE(app.description(u"Update app"_s), u"Opens externally"_s);
        click(app, u"Update app"_s);
        QTRY_COMPARE(app.openedLinks, QList{releases});
        QVERIFY(app.has(oldVersion));
        click(app, u"Cancel"_s);
        QTRY_COMPARE(app.route(), Route::Main);
        QTRY_COMPARE(app.items(u"Page"_s).size(), 1);

        open(app, Route::ProblemReport);
        click(app, u"Continue anyway"_s);
        QTRY_VERIFY(!app.has(oldVersion));
        QCOMPARE(app.route(), Route::ProblemReport);
        QCOMPARE(app.focusName(), title);
        review(app, message);
    }

    void canNotUpdateWhileTheInternetIsBlocked() {
        AppForTests app(u"upgrade-available"_s);
        waitForUpdate(app);
        app.service.control(
            u"event"_s,
            {{u"value"_s, QJsonObject{{u"tunnel_state"_s,
                                       QJsonObject{{u"disconnected"_s,
                                                    QJsonObject{{u"locked_down"_s, true}}}}}}}});
        open(app, Route::ProblemReport);
        app.waitFor(oldVersion);
        QTRY_VERIFY(!app.isEnabled(u"Update app"_s));
        QVERIFY(app.isEnabled(u"Continue anyway"_s));
    }

    void fitsBothSizes() {
        AppForTests app;
        open(app, Route::ProblemReport);
        for (const bool reviews : {false, true}) {
            if (reviews)
                review(app, message);
            for (const auto &size : {QSize(800, 640), QSize(640, 480)}) {
                app.resize(size);
                const auto *area = app.items(u"ScrollArea"_s).first();
                QVERIFY(area->property("contentHeight").toReal() <= area->height());
                const auto *field =
                    app.control(reviews ? title : messageField, QAccessible::EditableText);
                QVERIFY(field->height() >= 60);
            }
        }
    }

    // Nothing leads there on Linux any more, because the app can't install packages (X-12).
    void leadsToTheReleases() {
        AppForTests app;
        open(app, Route::AppUpgrade);
        QVERIFY(app.has(u"You are using the latest version"_s));
        QVERIFY(app.has(u"Latest version: "_s + app.session.versions.current()));
        QVERIFY(!app.isEnabled(u"Download & install"_s));
        // The large title is as high as its line, whatever Qt makes of its letters.
        auto titles = app.items(u"UiText"_s);
        titles.removeIf([](const QQuickItem *item) {
            return item->property("text").toString() != u"Update available" ||
                   item->property("font").value<QFont>().pixelSize() != 26;
        });
        QCOMPARE(titles.size(), 1);
        QCOMPARE(titles.first()->height(), 32.0);

        AppForTests old(u"upgrade-available"_s);
        waitForUpdate(old);
        open(old, Route::AppUpgrade);
        QVERIFY(old.has(u"Version 2027.1"_s, QAccessible::Heading));
        QVERIFY(old.has(u"Better on Linux"_s));
        QVERIFY(!old.has(u"You are using the latest version"_s));
        click(old, u"Download & install"_s);
        QTRY_COMPARE(old.openedLinks, QList{releases});
        QVERIFY(!old.service.takeCalls().contains(u"AppUpgrade"_s));
    }
};

QTEST_MAIN(ProblemReportTest)
#include "tst_problem-report.moc"
