// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QPointer>
#include <QWindow>

#include <functional>
#include <memory>

namespace krtek::app {

// Keeps the name of a window valid until it is deleted.
class WindowClaim {
public:
    virtual ~WindowClaim() = default;
};

// Says at once or later how the desktop's portals name the window that a dialog belongs to, unless the
// result is deleted before. The name is empty if there is no window, or no way to name it.
using WindowNamed = std::function<void(const QString &name)>;
using ClaimWindow = std::function<std::unique_ptr<WindowClaim>(const WindowNamed &named)>;

// As the portals want it for X11.
QString x11WindowName(WId window);

// The window of the app, for dialogs that other programs open for it. They are then above it.
class ParentWindow {
public:
    void setWindow(QWindow *window) { m_window = window; }
    std::unique_ptr<WindowClaim> claim(const WindowNamed &named) const;

private:
    QPointer<QWindow> m_window;
};

} // namespace krtek::app
