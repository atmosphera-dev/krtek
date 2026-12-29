// SPDX-License-Identifier: GPL-3.0-or-later
#include "focus-return.h"

#include <QQuickWindow>

namespace krtek::ui {

Qt::FocusReason FocusReturn::remember(QQuickItem *item) {
    m_item = item && item->window() ? item->window()->activeFocusItem() : nullptr;
    // Who types in a field uses the keyboard, however they have come there.
    m_isKeyboard = m_item && (m_item->property("visualFocus").toBool() ||
                              m_item->flags().testFlag(QQuickItem::ItemAcceptsInputMethod));
    return m_isKeyboard ? Qt::TabFocusReason : Qt::PopupFocusReason;
}

void FocusReturn::giveBack() {
    if (m_item && m_item->isEnabled() && m_item->isVisible()) {
        const auto reason = m_isKeyboard ? Qt::TabFocusReason : Qt::PopupFocusReason;
        m_item->forceActiveFocus(reason);
        // Qt can have brought the focus back already, and then this changes nothing but the ring.
        if (m_item->property("focusReason").isValid())
            m_item->setProperty("focusReason", reason);
    }
    m_item = nullptr;
}

} // namespace krtek::ui
