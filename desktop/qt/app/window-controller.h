// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "window-state.h"

#include <QObject>
#include <QPointer>
#include <QScreen>
#include <QTimer>
#include <QWindow>

#include <chrono>

namespace krtek::app {

// Who decides where a window is and how large it is. X11 lets the app do it. Wayland doesn't tell
// where the window is, and gives it the size that a tile has.
enum class WindowPlacement { ByApp, ByCompositor };

WindowPlacement placementOn(const QString &platformName);

// Opens the window the way the user left it, and remembers what they change.
class WindowController : public QObject {
    Q_OBJECT

public:
    // What happens to a new window for so long is not the user's doing.
    static constexpr std::chrono::milliseconds settleDelay{500};
    // A change is saved when nothing else has changed for so long.
    static constexpr std::chrono::milliseconds saveDelay{500};

    WindowController(QWindow &window, WindowStateStore &store, WindowPlacement placement,
                     QObject *parent = nullptr);
    ~WindowController() override;

    // The token comes from whoever asks for the window, and lets it come to the front on Wayland.
    void show(const QString &activationToken = {});
    void hide();
    // Shown is also a window behind others or a minimized one.
    void toggle(const QString &activationToken = {});
    // Whether the user can have it in front of them.
    bool isVisible() const;

protected:
    bool eventFilter(QObject *object, QEvent *event) override;

private:
    QSize storedSize() const;
    bool hasSizeOfItsOwn() const;
    void place(const QRect &bounds);
    void rememberFrame();
    QPoint framePosition() const;
    void followScreen();
    void onVisibleChanged(bool visible);
    void onChanged();
    void restoreSize();
    void onScaleChanged();
    void bringBackOntoScreen();
    void saveChange();
    void save();

    QWindow &m_window;
    WindowStateStore &m_store;
    WindowPlacement m_placement;
    QPointer<QScreen> m_screen;
    QTimer m_settleTimer;
    QTimer m_saveTimer;
    bool m_isRestored = false;
    QMargins m_frame; // around the window when it was last shown
};

} // namespace krtek::app
