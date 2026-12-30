// SPDX-License-Identifier: GPL-3.0-or-later
#include "parent-window.h"

#include "wayland-window-claim.h"

#include <QGuiApplication>

using namespace Qt::StringLiterals;

namespace krtek::app {

QString x11WindowName(WId window) {
    return u"x11:"_s + QString::number(window, 16);
}

std::unique_ptr<WindowClaim> ParentWindow::claim(const WindowNamed &named) const {
    const bool isShown = m_window && m_window->isVisible();
    const QString platform = isShown ? QGuiApplication::platformName() : QString();
    if (platform == u"wayland")
        return WaylandWindowClaim::make(*m_window, named);
    named(platform == u"xcb" ? x11WindowName(m_window->winId()) : QString());
    return nullptr;
}

} // namespace krtek::app
