// SPDX-License-Identifier: GPL-3.0-or-later
#include "wayland-window-claim.h"

#include "xdg-foreign-unstable-v2-client.h"

#include <QGuiApplication>
#include <QLibraryInfo>
#include <QVersionNumber>

#include <cstring>
#include <utility>

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

wl_display *display() {
#if QT_CONFIG(wayland)
    if (const auto *wayland = qGuiApp->nativeInterface<QNativeInterface::QWaylandApplication>())
        return wayland->display();
#endif
    return nullptr;
}

// The compositor only takes a window that is on the screen. Before 6.9 Qt has a number of its own there,
// and no public way to the surface.
wl_surface *surfaceOf(const QWindow *window) {
    if (!window || !window->isExposed() || QLibraryInfo::version() < QVersionNumber(6, 9))
        return nullptr;
    return reinterpret_cast<wl_surface *>(window->winId());
}

} // namespace

std::unique_ptr<WindowClaim> WaylandWindowClaim::make(QWindow &window, const WindowNamed &named) {
    if (display() && surfaceOf(&window))
        return std::unique_ptr<WindowClaim>(new WaylandWindowClaim(window, named));
    named({});
    return nullptr;
}

WaylandWindowClaim::WaylandWindowClaim(QWindow &window, WindowNamed named)
    : m_window(&window), m_named(std::move(named)) {
    static const wl_registry_listener onListed = {
        .global =
            [](void *self, wl_registry *registry, uint32_t id, const char *interface, uint32_t) {
                static_cast<WaylandWindowClaim *>(self)->findExporter(registry, id, interface);
            },
        .global_remove = [](void *, wl_registry *, uint32_t) {}};
    static const wl_callback_listener onAllListed = {
        .done = [](void *self, wl_callback *, uint32_t) {
            static_cast<WaylandWindowClaim *>(self)->exportWindow();
        }};
    // Qt hears the answers, as those to its own questions.
    m_registry = wl_display_get_registry(display());
    wl_registry_add_listener(m_registry, &onListed, this);
    m_allListed = wl_display_sync(display());
    wl_callback_add_listener(m_allListed, &onAllListed, this);
}

WaylandWindowClaim::~WaylandWindowClaim() {
    if (m_exported)
        zxdg_exported_v2_destroy(m_exported);
    if (m_exporter)
        zxdg_exporter_v2_destroy(m_exporter);
    wl_callback_destroy(m_allListed);
    wl_registry_destroy(m_registry);
}

void WaylandWindowClaim::findExporter(wl_registry *registry, uint32_t id, const char *interface) {
    if (!m_exporter && std::strcmp(interface, zxdg_exporter_v2_interface.name) == 0)
        m_exporter = static_cast<zxdg_exporter_v2 *>(
            wl_registry_bind(registry, id, &zxdg_exporter_v2_interface, 1));
}

void WaylandWindowClaim::exportWindow() {
    // It may have been closed meanwhile.
    auto *surface = surfaceOf(m_window);
    if (!m_exporter || !surface)
        return tell({});
    static const zxdg_exported_v2_listener onExported = {.handle = [](void *self,
                                                                      zxdg_exported_v2 *,
                                                                      const char *handle) {
        static_cast<WaylandWindowClaim *>(self)->tell(u"wayland:"_s + QString::fromUtf8(handle));
    }};
    m_exported = zxdg_exporter_v2_export_toplevel(m_exporter, surface);
    zxdg_exported_v2_add_listener(m_exported, &onExported, this);
}

void WaylandWindowClaim::tell(const QString &name) {
    // Only once, and nothing may follow: whoever hears it can delete this.
    if (const auto named = std::exchange(m_named, nullptr))
        named(name);
}

} // namespace krtek::app
