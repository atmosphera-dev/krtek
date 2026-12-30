// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QRect>
#include <QSize>

namespace krtek {

// Sizes of what is inside of the window's frame.
inline constexpr QSize defaultWindowSize{800, 640};
inline constexpr QSize smallestWindowSize{640, 480};

// The largest size that fits the screen, but never smaller than the smallest window.
QSize fitWindowSize(QSize size, QSize available);

// Moves and shrinks a window as little as needed to have all of it on the screen.
QRect fitWindowBounds(const QRect &bounds, const QRect &screen);

// For the first time that a window opens.
QRect windowInTheMiddle(QSize size, const QRect &screen);

enum class WindowReaction { Ignore, Restore, Save };

// What to do when the window has another size or place. Only a window that has been shown for a while
// is changed by the user. Before that the system moves it, and can count a title bar as content.
WindowReaction reactionToWindowChange(bool isShown, bool isSettling);

} // namespace krtek
