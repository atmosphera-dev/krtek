// SPDX-License-Identifier: GPL-3.0-or-later
#include "focus-return.h"

#include <QQuickWindow>

namespace krtek::ui {

namespace {

QQuickItem *placeOf(const QQuickItem *item) {
    auto *place = item ? item->parentItem() : nullptr;
    while (place && !place->isFocusScope())
        place = place->parentItem();
    return place;
}

} // namespace

Qt::FocusReason FocusReturn::remember(QQuickItem *item) {
    m_item = item && item->window() ? item->window()->activeFocusItem() : nullptr;
    m_place = placeOf(m_item);
    m_isOpen = true;
    // Who types in a field uses the keyboard, however they have come there.
    m_isKeyboard = m_item && (m_item->property("visualFocus").toBool() ||
                              m_item->flags().testFlag(QQuickItem::ItemAcceptsInputMethod));
    return m_isKeyboard ? Qt::TabFocusReason : Qt::PopupFocusReason;
}

void FocusReturn::giveBack() {
    m_isOpen = false;
    if (m_item && m_item->isEnabled() && m_item->isVisible())
        focus(*m_item);
    else if (m_place)
        m_place->forceActiveFocus(Qt::PopupFocusReason);
    m_item = nullptr;
}

void FocusReturn::giveTo(QQuickItem *item) {
    if (m_isOpen)
        m_item = item;
    else if (item)
        focus(*item);
}

void FocusReturn::focus(QQuickItem &item) {
    const auto reason = m_isKeyboard ? Qt::TabFocusReason : Qt::PopupFocusReason;
    item.forceActiveFocus(reason);
    // Qt can have brought the focus back already, and then this changes nothing but the ring.
    if (item.property("focusReason").isValid())
        item.setProperty("focusReason", reason);
}

} // namespace krtek::ui
