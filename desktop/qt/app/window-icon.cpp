// SPDX-License-Identifier: GPL-3.0-or-later
#include "window-icon.h"

#include "home/frame.h"

namespace krtek::app {

WindowIcon::WindowIcon(QWindow &window, const Home &home, QObject *parent)
    : QObject(parent), m_window(window), m_home(home) {
    connect(&home, &Home::changed, this, &WindowIcon::update);
    show(m_shown);
    update();
}

void WindowIcon::update() {
    const auto picture = home::reachedPicture(m_home.state());
    if (picture && *picture != m_shown)
        show(*picture);
}

void WindowIcon::show(mascot::Picture picture) {
    m_shown = picture;
    m_window.setIcon(m_pictures.icon(picture));
}

} // namespace krtek::app
