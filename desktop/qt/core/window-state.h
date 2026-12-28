// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "preferences-file.h"
#include "window-size.h"

#include <optional>

namespace krtek {

// The size and position of the window from the last time.
struct WindowState {
    QSize size = defaultWindowSize;
    // Missing until the window has been shown, and on systems that don't tell where a window is.
    std::optional<QPoint> position = std::nullopt;

    friend bool operator==(const WindowState &, const WindowState &) = default;
};

// Anything that can't be used is ignored.
WindowState readWindowState(const QJsonObject &contents);

class WindowStateStore {
public:
    explicit WindowStateStore(const QString &path = preferencesFolder() +
                                                    QStringLiteral("/window-state.json"));

    const WindowState &state() const { return m_state; }
    // Without a position the last one stays, for a session that knows positions.
    void save(const WindowState &state);

private:
    PreferencesFile m_file;
    WindowState m_state;
};

} // namespace krtek
