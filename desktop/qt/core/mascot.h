// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QString>

namespace krtek::mascot {
Q_NAMESPACE

// What the mole can look like: its hat and flowers show Mullvad and WireGuard.
enum class Picture {
    Disconnected,
    WireGuard,
    WireGuardError,
    Mullvad,
    Both,
    MullvadWireGuardError,
    Frozen,
    FrozenWireGuard,
    FrozenWireGuardError,
};
Q_ENUM_NS(Picture)

// The name of the file.
QString fileName(Picture picture);

// They differ while something connects.
struct State {
    Picture established = Picture::Disconnected;
    Picture destination = Picture::Disconnected;

    bool operator==(const State &) const = default;
};

enum class Mode { Once, Loop };
enum class Direction { BottomToTop, TopToBottom };
enum class Band { BottomHalf, FullHeight };

struct Transition {
    Picture from = Picture::Disconnected;
    Picture to = Picture::Disconnected;
    Mode mode = Mode::Once;
    Direction direction = Direction::BottomToTop;
    Band band = Band::BottomHalf;

    bool operator==(const Transition &) const = default;
};

Transition transition(const State &previous, const State &next);

// Whether a running wipe already leads to the right picture and may finish instead of starting over.
bool shouldKeepWipe(const Transition &active, const Transition &next);

Direction wipeDirection(Picture from, Picture to);
Band wipeBand(Picture from, Picture to);

// The soft edge of the wipe, as fractions of the height.
struct Mask {
    qreal start = 0;
    qreal end = 0;
};
Mask revealMask(qreal progress, Direction direction, Band band);

// How much of the new picture shows at a height, from 0 to 1. The rest is the old picture. Outside of
// the band that is all of it.
qreal revealedAt(qreal height, qreal progress, Direction direction, Band band);

inline constexpr int wipeDuration = 1600;

// The way from what was shown to what is shown next.
class Wipe {
public:
    explicit Wipe(Picture picture = Picture::Disconnected);

    void show(const State &state, bool reducedMotion);
    // Goes on for some milliseconds. While connecting it starts over as long as it takes.
    void advance(int elapsed);
    void finish() { m_progress = 1; }

    const Transition &current() const { return m_transition; }
    qreal progress() const { return m_progress; }
    bool isFinished() const { return m_progress >= 1; }

private:
    State m_state;
    Transition m_transition;
    qreal m_progress = 1;
};

} // namespace krtek::mascot
