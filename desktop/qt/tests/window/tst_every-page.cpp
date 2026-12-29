// SPDX-License-Identifier: GPL-3.0-or-later
// What holds for every page of Mullvad's settings and servers. From inherited-screens.spec.ts.
#include "page-steps.h"

#include <QSet>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

const QList<Route> pages{Route::VpnSettings,      Route::AntiCensorship,
                         Route::WireguardPort,    Route::Lwo,
                         Route::UdpOverTcp,       Route::Shadowsocks,
                         Route::SettingsImport,   Route::SettingsTextImport,
                         Route::DaitaSettings,    Route::MultihopSettings,
                         Route::ApiAccessMethods, Route::EditApiAccessMethods,
                         Route::AutoConnect,      Route::UserInterfaceSettings,
                         Route::SelectLanguage,   Route::AppInfo,
                         Route::Changelog};

QString describe(QQuickItem *item) {
    const auto *interface = QAccessible::queryAccessibleInterface(item);
    const auto text = item->property("text").toString();
    return u"%1 \"%2\""_s.arg(QString::fromLatin1(item->metaObject()->className()),
                              text.isEmpty() && interface ? interface->text(QAccessible::Name)
                                                          : text);
}

QRectF sceneRect(const QQuickItem *item) {
    return item->mapRectToScene(QRectF({}, item->size()));
}

// The slides of a carousel are beside each other, and one of them is seen.
bool isOnAnotherSlide(const QQuickItem *item, const QRectF &column) {
    for (; item; item = item->parentItem()) {
        if (QByteArray(item->metaObject()->className()).startsWith("PictureSlide"))
            return sceneRect(item).left() < column.left() - 1 ||
                   sceneRect(item).right() > column.right() + 1;
    }
    return false;
}

QStringList layoutProblems(AppForTests &app) {
    QStringList problems;
    const bool isCompact = app.window.width() < 720 || app.window.height() < 560;
    const auto column = sceneRect(app.item(u"page-host"_s));
    const auto room = column.adjusted(isCompact ? 4 : 8, 0, isCompact ? -16 : -24, 0);
    const auto *page = app.items(u"Page"_s).first();
    int contents = 0;
    for (const auto &type : {u"UiText"_s, u"MarkedText"_s, u"BaseButton"_s, u"FieldInput"_s}) {
        for (auto *item : app.items(type)) {
            if (!page->isAncestorOf(item) || item->size().isEmpty() ||
                isOnAnotherSlide(item, column))
                continue;
            ++contents;
            const auto rect = sceneRect(item);
            if (rect.left() < room.left() - 0.5 || rect.right() > room.right() + 0.5)
                problems << u"%1 is at %2 to %3, outside of %4 to %5"_s.arg(describe(item))
                                .arg(rect.left())
                                .arg(rect.right())
                                .arg(room.left())
                                .arg(room.right());
            // One line may be cut with "...".
            if (type != u"FieldInput" &&
                item->property("contentWidth").toReal() > item->width() + 1)
                problems << u"%1 is cut off"_s.arg(describe(item));
        }
    }
    if (contents < 2)
        problems << u"the page is empty"_s;
    const auto *title = page->property("titleItem").value<QQuickItem *>();
    if (!title || qAbs(sceneRect(title).center().y() - column.top() - (isCompact ? 26 : 32)) > 1)
        problems << u"the title is not at its place"_s;
    for (auto *buttons : app.items(u"EditorFooter"_s) + app.items(u"PageButtons"_s)) {
        if (sceneRect(buttons).bottom() > column.bottom() + 0.5)
            problems << u"the buttons at the bottom are not on the screen"_s;
    }
    return problems;
}

// Goes through the page with Tab until the focus leaves it.
QStringList keyboardProblems(AppForTests &app, qsizetype &reached) {
    QStringList problems;
    const auto column = sceneRect(app.item(u"page-host"_s));
    const auto *page = app.items(u"Page"_s).first();
    QSet<QQuickItem *> visited;
    for (int i = 0; i < 80; ++i) {
        app.press(Qt::Key_Tab);
        auto *item = app.window.activeFocusItem();
        reached = visited.size();
        if (!item || !page->isAncestorOf(item))
            return problems;
        if (visited.contains(item))
            return problems << u"the focus goes back to %1"_s.arg(describe(item));
        visited << item;
        app.window.grabWindow();
        const auto rect = sceneRect(item);
        if (rect.bottom() <= column.top() || rect.top() >= column.bottom())
            problems << u"%1 has the focus, but is not on the screen"_s.arg(describe(item));
        // A field shows it with its outline, and so does the row that it is in.
        bool isField = item->flags().testFlag(QQuickItem::ItemAcceptsInputMethod);
        for (const auto *row = item; row; row = row->parentItem())
            isField |= row->property("focused").toBool();
        if (!isField && app.items(u"FocusRing"_s).size() != 1)
            problems << u"%1 doesn't show that it has the focus"_s.arg(describe(item));
    }
    return problems << u"the focus never leaves the page"_s;
}

void open(AppForTests &app, Route route) {
    app.session.navigation.push(route);
    waitForPage(app, route);
}

QString nameOf(Route route) {
    return QString::fromLatin1(QMetaEnum::fromType<Route>().valueToKey(int(route)));
}

} // namespace

class EveryPageTest : public QObject {
    Q_OBJECT

private slots:
    void fits_data() {
        QTest::addColumn<QSize>("size");
        QTest::addColumn<QString>("scene");
        for (const auto &size : {QSize(800, 640), QSize(640, 480)}) {
            for (const auto &scene : {u"logged-in"_s, u"custom-dns"_s, u"long-names"_s})
                QTest::addRow("%d %s", size.width(), qPrintable(scene)) << size << scene;
        }
    }

    void fits() {
        QFETCH(QSize, size);
        QFETCH(QString, scene);
        AppForTests app(scene);
        app.resize(size);
        QStringList problems;
        for (const auto route : pages) {
            open(app, route);
            app.window.grabWindow();
            for (const auto &problem : layoutProblems(app))
                problems << nameOf(route) + u": "_s + problem;
            app.session.navigation.pop();
            waitForPage(app, Route::Main);
        }
        QVERIFY2(problems.isEmpty(), qPrintable(problems.join(u'\n')));
    }

    void worksWithTheKeyboardAlone() {
        AppForTests app;
        app.resize({640, 480});
        QStringList problems;
        for (const auto route : pages) {
            open(app, route);
            qsizetype reached = 0;
            for (const auto &problem : keyboardProblems(app, reached))
                problems << nameOf(route) + u": "_s + problem;
            // There is only text to read.
            if (reached == 0 && route != Route::Changelog)
                problems << nameOf(route) + u": nothing can be reached"_s;
            app.session.navigation.pop();
            waitForPage(app, Route::Main);
        }
        QVERIFY2(problems.isEmpty(), qPrintable(problems.join(u'\n')));
    }
};

QTEST_MAIN(EveryPageTest)
#include "tst_every-page.moc"
