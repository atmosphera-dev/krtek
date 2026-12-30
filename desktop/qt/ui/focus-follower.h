// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QPointer>
#include <QQuickItem>

namespace krtek::ui {

// Scrolls to what gets the focus, when the user goes through a page with the keyboard. In a field with
// several lines that is where the user types.
class FocusFollower : public QObject {
    Q_OBJECT
    QML_ELEMENT
    // A Flickable.
    Q_PROPERTY(QQuickItem *view READ view WRITE setView NOTIFY viewChanged FINAL)

public:
    using QObject::QObject;

    QQuickItem *view() const { return m_view; }
    void setView(QQuickItem *view);

    // As little as needed to see all of the item, with some space around it.
    Q_INVOKABLE void show(QQuickItem *item);
    // As far as there is something to scroll.
    Q_INVOKABLE void showInMiddle(QQuickItem *item);
    Q_INVOKABLE void showAtTop(QQuickItem *item);
    Q_INVOKABLE bool pageKey(int key, int modifiers);

signals:
    void viewChanged();

private slots:
    void followCaret();

private:
    void watch(QQuickWindow *window);
    void onFocusChanged();
    QQuickItem *itemWithFocus() const;
    // Where the item is in the view when that is scrolled to its start.
    qreal placeOf(QQuickItem &item) const;
    void scrollTo(qreal position);

    QPointer<QQuickItem> m_view;
    QMetaObject::Connection m_connection;
    QPointer<QQuickItem> m_text; // of several lines, with the focus
};

} // namespace krtek::ui
