// SPDX-License-Identifier: GPL-3.0-or-later
// What holds for every page, whoever made it.
#include "account/account-routes.h"
#include "app-for-tests.h"

#include <QMetaEnum>
#include <QRegularExpression>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

QString nameOf(Route route) {
    return QString::fromLatin1(QMetaEnum::fromType<Route>().valueToKey(int(route)));
}

QList<Route> allPages() {
    QList<Route> routes;
    const auto known = QMetaEnum::fromType<Route>();
    for (int i = 0; i < known.keyCount(); ++i)
        routes << Route(known.value(i));
    return routes;
}

// What can be read below an item, and what a screen reader is told about it. What was announced is over.
void collectTexts(QQuickItem *item, QStringList &texts) {
    if (!item->isVisible() || QByteArray(item->metaObject()->className()).startsWith("Announcer_"))
        return;
    if (const QString text = item->property("text").toString(); !text.isEmpty())
        texts << text;
    if (auto *interface = QAccessible::queryAccessibleInterface(item)) {
        for (const auto kind : {QAccessible::Name, QAccessible::Description}) {
            if (const QString text = interface->text(kind); !text.isEmpty())
                texts << text;
        }
    }
    for (auto *child : item->childItems())
        collectTexts(child, texts);
}

QStringList textsOf(AppForTests &app) {
    QStringList texts;
    collectTexts(app.window.contentItem(), texts);
    texts.sort();
    return texts;
}

// Answers of the service are still on their way when a page opens.
QStringList settledTexts(AppForTests &app) {
    auto texts = textsOf(app);
    for (int same = 0; same < 3; ++same) {
        QTest::qWait(10);
        if (const auto next = textsOf(app); next != texts) {
            texts = next;
            same = 0;
        }
    }
    return texts;
}

// Opens it from the main page. False if there is nothing to see on it in this state, so the app leaves it.
bool openPage(AppForTests &app, Route route) {
    auto &navigation = app.session.navigation;
    // Not always at once, but with the next news about the account.
    if (!app.session.account.isLoggedIn() && account::isForgottenWithAccount(route))
        return false;
    navigation.reset(Route::Main);
    if (route != Route::Main)
        navigation.push(route);
    const auto isStill = [&app] {
        return app.session.navigation.shown().id == app.session.navigation.current().id &&
               app.items(u"Page"_s).size() == 1;
    };
    // The app can leave it again as soon as it is open.
    QTest::qWait(20);
    if (!QTest::qWaitFor(isStill))
        qFatal("%ls does not open", qUtf16Printable(nameOf(route)));
    if (app.route() != route)
        return false;
    // Its list is read in the background.
    if (route == Route::SplitTunneling &&
        !QTest::qWaitFor([&app] { return !app.items(u"AppRow"_s).isEmpty(); }))
        qFatal("The apps are not shown");
    return true;
}

// Instead of what this computer has.
app::Apps::Options oneApp() {
    return {.read = [](const QString &) {
        return QList<desktop::App>{
            {.path = u"/usr/share/applications/shovel.desktop"_s, .name = u"Shovel"_s}};
    }};
}

// As the user does it, on the page with the languages.
void chooseLanguage(AppForTests &app, const QString &language) {
    app.preferences.change([&language](auto &values) { values.preferredLocale = language; });
}

} // namespace

class AllPagesTest : public QObject {
    Q_OBJECT

private slots:
    // Then a page may compare with the value of another enum.
    void init() { QTest::failOnWarning(QRegularExpression(u"name clash"_s)); }

    void changesEveryTextWithTheLanguage_data() {
        QTest::addColumn<QString>("scene");
        for (const char *scene : {"both-connected", "logged-out", "out-of-time", "split-dns",
                                  "split-dns-needs-attention", "tunnel-failed", "blocked"})
            QTest::newRow(scene) << QString::fromLatin1(scene);
    }

    // A page that was open during the change looks like one that opens after it.
    void changesEveryTextWithTheLanguage() {
        QFETCH(const QString, scene);
        const QDateTime now(QDate(2026, 12, 28), QTime(12, 0), QTimeZone::UTC);
        AppForTests app({.scene = scene, .now = now, .apps = oneApp()});
        AppForTests german({.scene = scene, .now = now, .language = u"de"_s, .apps = oneApp()});
        int compared = 0;
        for (const auto route : allPages()) {
            if (!openPage(app, route) || !openPage(german, route))
                continue;
            const auto expected = settledTexts(german);
            const auto before = settledTexts(app);
            chooseLanguage(app, u"de"_s);
            // Nothing is waited for: a later event could hide that a page missed the change.
            QCoreApplication::processEvents();
            if (const auto actual = textsOf(app); actual != expected) {
                for (const auto &text : actual) {
                    if (!expected.contains(text))
                        qWarning().noquote() << nameOf(route) << "still has" << text;
                }
                for (const auto &text : expected) {
                    if (!actual.contains(text))
                        qWarning().noquote() << nameOf(route) << "does not have" << text;
                }
                QTest::qFail("Texts stay as they were", __FILE__, __LINE__);
            }
            QVERIFY2(before != expected, qPrintable(nameOf(route)));
            chooseLanguage(app, PreferenceValues().preferredLocale);
            ++compared;
        }
        QVERIFY(compared > 2);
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
        }
    }
};

QTEST_MAIN(AllPagesTest)
#include "tst_all-pages.moc"
