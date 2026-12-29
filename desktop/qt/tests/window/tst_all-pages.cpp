// SPDX-License-Identifier: GPL-3.0-or-later
// What holds for every page, whoever made it.
#include "app-for-tests.h"
#include "page-kinds.h"

#include <QMetaEnum>
#include <QRegularExpression>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

bool hasPage(Route route) {
    return app::pageKind(route).file != u"PlaceholderPage.qml";
}

QString nameOf(Route route) {
    return QString::fromLatin1(QMetaEnum::fromType<Route>().valueToKey(int(route)));
}

QList<Route> allPages() {
    QList<Route> routes;
    const auto known = QMetaEnum::fromType<Route>();
    for (int i = 0; i < known.keyCount(); ++i) {
        if (const auto route = Route(known.value(i)); hasPage(route))
            routes << route;
    }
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

// Opens it from the main page. False if there is nothing to see on it in this state, so the app has left it.
bool openPage(AppForTests &app, Route route) {
    auto &navigation = app.session.navigation;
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
    return app.route() == route;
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
        AppForTests app({.scene = scene, .now = now});
        AppForTests german({.scene = scene, .now = now, .language = u"de"_s});
        int compared = 0;
        for (const auto route : allPages()) {
            if (!openPage(app, route) || !openPage(german, route))
                continue;
            const auto before = textsOf(app);
            app.catalog.setLanguage(u"de"_s);
            if (!QTest::qWaitFor([&] { return textsOf(app) == textsOf(german); }, 1000)) {
                const auto actual = textsOf(app);
                const auto expected = textsOf(german);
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
            QVERIFY2(before != textsOf(app), qPrintable(nameOf(route)));
            app.catalog.setLanguage(u"en"_s);
            ++compared;
        }
        QVERIFY(compared > 2);
    }

    void givesTheFocusToTheTitle() {
        AppForTests app({.scene = u"both-connected"_s});
        for (const auto route : allPages()) {
            // These two are where the app starts, and have none.
            if (route == Route::Main || route == Route::Launch || !openPage(app, route))
                continue;
            const auto *title = QAccessible::queryAccessibleInterface(app.window.activeFocusItem());
            QVERIFY2(title && title->role() == QAccessible::Heading, qPrintable(nameOf(route)));
            QVERIFY2(!title->text(QAccessible::Name).isEmpty(), qPrintable(nameOf(route)));
        }
    }
};

QTEST_MAIN(AllPagesTest)
#include "tst_all-pages.moc"
