// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "home.h"
#include "tray-pictures.h"

#include <QWindow>

namespace krtek::app {

// The icon of the window: the same mole as in the tray, without its dot. It changes once a state is reached. While
// something connects it stays as it is. Qt hands it to the desktop, on Wayland since 6.9 and only if that takes it.
class WindowIcon : public QObject {
    Q_OBJECT

public:
    WindowIcon(QWindow &window, const Home &home, QObject *parent = nullptr);

private:
    void update();
    void show(mascot::Picture picture);

    QWindow &m_window;
    const Home &m_home;
    TrayPictures m_pictures;
    mascot::Picture m_shown = mascot::Picture::Disconnected;
};

} // namespace krtek::app
