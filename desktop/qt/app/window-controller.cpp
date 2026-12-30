// SPDX-License-Identifier: GPL-3.0-or-later
#include "window-controller.h"

#include <QEvent>
#include <QGuiApplication>
#include <QScopeGuard>

using namespace Qt::StringLiterals;

namespace krtek::app {

WindowPlacement placementOn(const QString &platformName) {
    return platformName == u"xcb" ? WindowPlacement::ByApp : WindowPlacement::ByCompositor;
}

WindowController::WindowController(QWindow &window, WindowStateStore &store,
                                   WindowPlacement placement, QObject *parent)
    : QObject(parent), m_window(window), m_store(store), m_placement(placement) {
    m_settleTimer.setSingleShot(true);
    m_settleTimer.setInterval(settleDelay);
    connect(&m_settleTimer, &QTimer::timeout, this, &WindowController::restoreSize);
    m_saveTimer.setSingleShot(true);
    m_saveTimer.setInterval(saveDelay);
    connect(&m_saveTimer, &QTimer::timeout, this, &WindowController::save);

    m_window.setMinimumSize(smallestWindowSize);
    m_window.resize(storedSize());
    if (m_placement == WindowPlacement::ByApp) {
        const auto position = m_store.state().position;
        if (auto *screen = position
                               ? QGuiApplication::screenAt(QRect(*position, storedSize()).center())
                               : nullptr)
            m_window.setScreen(screen);
        const QRect available = m_window.screen()->availableGeometry();
        place(position ? QRect(*position, m_store.state().size)
                       : windowInTheMiddle(storedSize(), available));
    }

    connect(&m_window, &QWindow::visibleChanged, this, &WindowController::onVisibleChanged);
    connect(&m_window, &QWindow::screenChanged, this, &WindowController::followScreen);
    for (const auto change :
         {&QWindow::xChanged, &QWindow::yChanged, &QWindow::widthChanged, &QWindow::heightChanged})
        connect(&m_window, change, this, &WindowController::onChanged);
    m_window.installEventFilter(this);
    followScreen();
}

WindowController::~WindowController() {
    saveChange();
}

void WindowController::show(const QString &activationToken) {
    if (hasSizeOfItsOwn())
        bringBackOntoScreen();
    // Qt takes it from there, once, for the next window that it shows or activates.
    const auto forget = qScopeGuard([] { qunsetenv("XDG_ACTIVATION_TOKEN"); });
    if (!activationToken.isEmpty())
        qputenv("XDG_ACTIVATION_TOKEN", activationToken.toUtf8());
    m_window.setWindowStates(m_window.windowStates() & ~Qt::WindowMinimized);
    m_window.setVisible(true);
    m_window.raise();
    m_window.requestActivate();
}

void WindowController::hide() {
    rememberFrame();
    m_window.setVisible(false);
}

void WindowController::toggle(const QString &activationToken) {
    if (isVisible())
        hide();
    else
        show(activationToken);
}

bool WindowController::isVisible() const {
    return m_window.isVisible() && !(m_window.windowStates() & Qt::WindowMinimized);
}

bool WindowController::eventFilter(QObject *object, QEvent *event) {
    if (event->type() == QEvent::DevicePixelRatioChange)
        onScaleChanged();
    if (event->type() == QEvent::Close)
        rememberFrame();
    return QObject::eventFilter(object, event);
}

QSize WindowController::storedSize() const {
    return fitWindowSize(m_store.state().size, m_window.screen()->availableSize());
}

// Not one that comes from the screen.
bool WindowController::hasSizeOfItsOwn() const {
    return !(m_window.windowStates() &
             (Qt::WindowMaximized | Qt::WindowMinimized | Qt::WindowFullScreen));
}

void WindowController::place(const QRect &bounds) {
    const QRect fitting = fitWindowBounds(bounds, m_window.screen()->availableGeometry());
    m_window.setFramePosition(fitting.topLeft());
    m_window.resize(fitting.size());
}

// Before it is hidden.
void WindowController::rememberFrame() {
    if (m_window.isVisible())
        m_frame = m_window.frameMargins();
}

// A hidden window has no frame, but comes back with the one that it had. Without that it would move by its
// title bar each time.
QPoint WindowController::framePosition() const {
    return m_window.isVisible() ? m_window.framePosition()
                                : m_window.position() - QPoint(m_frame.left(), m_frame.top());
}

void WindowController::followScreen() {
    if (m_screen)
        disconnect(m_screen, nullptr, this, nullptr);
    m_screen = m_window.screen();
    if (m_screen)
        connect(m_screen, &QScreen::availableGeometryChanged, this, [this] {
            if (m_window.isVisible() && hasSizeOfItsOwn())
                bringBackOntoScreen();
        });
}

void WindowController::onVisibleChanged(bool visible) {
    if (visible) {
        m_isRestored = false;
        m_settleTimer.start();
    } else {
        m_settleTimer.stop();
        saveChange();
    }
}

void WindowController::onChanged() {
    switch (reactionToWindowChange(m_window.isVisible(), m_settleTimer.isActive())) {
    case WindowReaction::Ignore:
        break;
    case WindowReaction::Restore:
        // Only once, since a tiling window manager insists on its own size.
        if (!m_isRestored)
            restoreSize();
        break;
    case WindowReaction::Save:
        m_saveTimer.start();
        break;
    }
}

// Some systems only decide after a window is shown that they draw no title bar. Its height then goes
// to the content, which would make the window grow every time it opens.
void WindowController::restoreSize() {
    if (m_placement == WindowPlacement::ByApp && hasSizeOfItsOwn() &&
        m_window.size() != storedSize()) {
        m_isRestored = true;
        m_window.resize(storedSize());
    }
}

// The size that comes with another scale of the same screen is not one that the user chose.
void WindowController::onScaleChanged() {
    if (m_placement == WindowPlacement::ByApp && m_window.screen() == m_screen &&
        m_window.isVisible() && hasSizeOfItsOwn()) {
        m_saveTimer.stop();
        m_window.resize(storedSize());
    }
}

void WindowController::bringBackOntoScreen() {
    if (m_placement == WindowPlacement::ByApp)
        place({framePosition(), m_window.size()});
}

// Saves a change that is still waiting to be saved.
void WindowController::saveChange() {
    if (m_saveTimer.isActive()) {
        m_saveTimer.stop();
        save();
    }
}

void WindowController::save() {
    if (!hasSizeOfItsOwn())
        return;
    WindowState state{.size = m_window.size()};
    if (m_placement == WindowPlacement::ByApp)
        state.position = framePosition();
    m_store.save(state);
}

} // namespace krtek::app
