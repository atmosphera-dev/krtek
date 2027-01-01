// SPDX-License-Identifier: GPL-3.0-or-later
#include "keyboard.h"

#include <QSet>

#include <algorithm>

using namespace Qt::StringLiterals;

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

bool hasControls(AppForTests &app) {
    const auto isControl = [](QQuickItem *item) {
        const auto *interface = QAccessible::queryAccessibleInterface(item);
        if (!interface || !item->isVisible() || interface->state().disabled)
            return false;
        switch (interface->role()) {
        case QAccessible::Button:
        case QAccessible::CheckBox:
        case QAccessible::ComboBox:
        case QAccessible::EditableText:
        case QAccessible::Link:
        case QAccessible::RadioButton:
            return true;
        default:
            return false;
        }
    };
    const auto inside = [&](const auto &again, QQuickItem *item) -> bool {
        return isControl(item) || std::ranges::any_of(item->childItems(), [&](QQuickItem *child) {
                   return again(again, child);
               });
    };
    return inside(inside, app.items(u"Page"_s).first());
}

QStringList keyboardProblems(AppForTests &app, qsizetype &reached) {
    QStringList problems;
    const auto column = sceneRect(app.item(u"page-host"_s));
    const auto *page = app.items(u"Page"_s).first();
    QSet<QQuickItem *> visited;
    for (int i = 0; i < 80; ++i) {
        app.press(Qt::Key_Tab);
        auto *item = app.window.activeFocusItem();
        reached = visited.size();
        if (!item || !page->isAncestorOf(item)) {
            // Where nothing has the focus from the start, it comes from the frame around the page.
            if (visited.isEmpty())
                continue;
            return problems;
        }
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
    return visited.isEmpty() ? problems : problems << u"the focus never leaves the page"_s;
}
