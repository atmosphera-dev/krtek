// SPDX-License-Identifier: GPL-3.0-or-later
#include "dropdown-state.h"

#include "list-keys.h"

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::ui {

void DropdownState::setOptions(const QVariantList &options) {
    m_options = options;
    findSelected();
}

void DropdownState::setValue(const QVariant &value) {
    m_value = value;
    findSelected();
}

void DropdownState::findSelected() {
    const auto option = std::ranges::find_if(m_options, [this](const QVariant &candidate) {
        return candidate.toMap().value(u"value"_s) == m_value;
    });
    m_selected = option == m_options.end() || !m_value.isValid()
                     ? -1
                     : static_cast<int>(option - m_options.begin());
    emit changed();
}

int DropdownState::highlighted() const {
    return highlightedOption(m_highlighted, count());
}

bool DropdownState::press(int key, bool isRepeated) {
    m_isPointing = false;
    const auto step = dropdownStep(static_cast<Qt::Key>(key), m_isOpen, highlighted(), count());
    if (!step)
        return false;
    if (isRepeated && step->action != DropdownAction::Highlight)
        return true;
    switch (step->action) {
    case DropdownAction::Open:
        show();
        break;
    case DropdownAction::Close:
        close();
        break;
    case DropdownAction::Highlight:
        highlight(step->index);
        emit moved(step->index);
        break;
    case DropdownAction::Select:
        select(step->index);
        break;
    }
    return true;
}

void DropdownState::show() {
    if (m_isOpen)
        return;
    m_isOpen = true;
    m_highlighted = qMax(m_selected, 0);
    emit changed();
}

void DropdownState::close() {
    if (!m_isOpen)
        return;
    m_isOpen = false;
    emit changed();
}

void DropdownState::highlight(int index) {
    if (m_highlighted == index)
        return;
    m_highlighted = index;
    emit changed();
}

void DropdownState::pointAt(int index) {
    if (m_isPointing)
        highlight(index);
}

void DropdownState::setWindow(QQuickWindow *window) {
    if (m_window == window)
        return;
    if (m_window)
        m_window->removeEventFilter(this);
    m_window = window;
    if (window)
        window->installEventFilter(this);
    emit windowChanged();
}

// It gets a movement before the options do.
bool DropdownState::eventFilter(QObject *watched, QEvent *event) {
    if (event->type() == QEvent::MouseMove || event->type() == QEvent::Wheel)
        m_isPointing = true;
    return QObject::eventFilter(watched, event);
}

void DropdownState::select(int index) {
    close();
    if (index >= 0 && index < count())
        emit chosen(m_options[index].toMap().value(u"value"_s));
}

} // namespace krtek::ui
