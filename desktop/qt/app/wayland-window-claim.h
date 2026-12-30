// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "parent-window.h"

struct wl_callback;
struct wl_registry;
struct zxdg_exported_v2;
struct zxdg_exporter_v2;

namespace krtek::app {

// Other programs don't know the windows of an app on Wayland. This asks the compositor for a name that they
// can use (xdg-foreign), and gives it back at the end.
class WaylandWindowClaim : public WindowClaim {
public:
    static std::unique_ptr<WindowClaim> make(QWindow &window, const WindowNamed &named);
    ~WaylandWindowClaim() override;
    Q_DISABLE_COPY_MOVE(WaylandWindowClaim)

private:
    WaylandWindowClaim(QWindow &window, WindowNamed named);
    void findExporter(wl_registry *registry, uint32_t id, const char *interface);
    void exportWindow();
    void tell(const QString &name);

    QPointer<QWindow> m_window;
    WindowNamed m_named;
    wl_registry *m_registry = nullptr;
    wl_callback *m_allListed = nullptr;
    zxdg_exporter_v2 *m_exporter = nullptr;
    zxdg_exported_v2 *m_exported = nullptr;
};

} // namespace krtek::app
