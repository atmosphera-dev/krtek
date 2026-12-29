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

private:
    QPointer<QQuickItem> m_item;
    bool m_isKeyboard = false;
};

} // namespace krtek::ui
