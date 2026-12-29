// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QPointer>
#include <QQuickItem>

namespace krtek::ui {

// Gives the focus back to what had it before a menu or a dialog has opened. Who has come there with the
// keyboard, or types in a field, sees the ring.
class FocusReturn : public QObject {
    Q_OBJECT
    QML_ELEMENT

public:
    using QObject::QObject;

    // `item` is any item of the window. Returns the reason to use for the first focus inside.
    Q_INVOKABLE Qt::FocusReason remember(QQuickItem *item);
    Q_INVOKABLE void giveBack();
    // When it closes, the focus goes here instead: what had it is gone.
    Q_INVOKABLE void giveTo(QQuickItem *item);

private:
    void focus(QQuickItem &item);

    QPointer<QQuickItem> m_item;
    // Where the item is, for when it is gone or can't have the focus any more.
    QPointer<QQuickItem> m_place;
    bool m_isOpen = false;
    bool m_isKeyboard = false;
};

} // namespace krtek::ui
