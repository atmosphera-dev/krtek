// SPDX-License-Identifier: GPL-3.0-or-later
// What holds for every page, whoever made it.
#include "every-page.h"

using namespace Qt::StringLiterals;
using namespace krtek;

class AllPagesTest : public QObject {
    Q_OBJECT

private slots:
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
        }
    }
};

QTEST_MAIN(AllPagesTest)
#include "tst_all-pages.moc"
