// SPDX-License-Identifier: GPL-3.0-or-later
// What holds for every page, whoever made it.
#include "every-route.h"

#include <QRegularExpression>

using namespace Qt::StringLiterals;
using namespace krtek;

class AllPagesTest : public QObject {
    Q_OBJECT

private slots:
    // Then a page may compare with the value of another enum.
    void init() { QTest::failOnWarning(QRegularExpression(u"name clash"_s)); }

    void showsAllOfTheNameOfASetting_data() {
        QTest::addColumn<QString>("language");
        for (const char *language : {"de", "fr", "pl", "ru", "th"})
            QTest::newRow(language) << QString::fromLatin1(language);
    }

    // On a second line if it is long, as in the old app. The rows of the main page keep their height instead.
    void showsAllOfTheNameOfASetting() {
        QFETCH(const QString, language);
        AppForTests app({.scene = u"upgrade-available"_s, .language = language});
        app.resize({640, 480});
        int rows = 0;
        for (const auto route : {Route::VpnSettings, Route::AutoConnect, Route::DaitaSettings,
                                 Route::UserInterfaceSettings, Route::AppInfo}) {
            QVERIFY(openPage(app, route));
            const auto all = app.items(u"SwitchRow"_s) + app.items(u"ActionRow"_s);
            for (const auto *row : all) {
                const auto *title = row->findChild<QQuickItem *>(u"title"_s);
                const QRectF inRow = title->mapRectToItem(row, title->boundingRect());
                const auto name = row->property("title").toString();
                QVERIFY2(!title->property("truncated").toBool(), qPrintable(name));
                QVERIFY2(row->boundingRect().contains(inRow), qPrintable(name));
                ++rows;
            }
        }
        QCOMPARE(rows, 17);
    }

    void givesTheFocusToTheTitleOrTheSearch() {
        AppForTests app({.scene = u"both-connected"_s, .apps = oneApp()});
        for (const auto route : allPages()) {
            // These two are where the app starts, and have none.
            if (route == Route::Main || route == Route::Launch || !openPage(app, route))
                continue;
            // Whoever looks for a location can type at once, as in the old app.
            const auto role =
                route == Route::SelectLocation ? QAccessible::EditableText : QAccessible::Heading;
            const auto *first = QAccessible::queryAccessibleInterface(app.window.activeFocusItem());
            QVERIFY2(first && first->role() == role, qPrintable(nameOf(route)));
            QVERIFY2(!first->text(QAccessible::Name).isEmpty(), qPrintable(nameOf(route)));
            // A frame is only for what was reached with the keyboard.
            QVERIFY2(app.items(u"FocusRing"_s).isEmpty(), qPrintable(nameOf(route)));
        }
    }
};

QTEST_MAIN(AllPagesTest)
#include "tst_all-pages.moc"
