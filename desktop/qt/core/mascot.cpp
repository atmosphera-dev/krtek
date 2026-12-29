// SPDX-License-Identifier: GPL-3.0-or-later
#include "mascot.h"

#include <array>

using namespace Qt::StringLiterals;

// Port of the Electron app's mascot.ts, which is a port of Android's MascotTransition.kt.
namespace krtek::mascot {

namespace {

enum class Mullvad { Off, Connected, Frozen };
enum class WireGuard { Off, Connected, Error };

struct Drawing {
    QLatin1StringView fileName;
    Mullvad mullvad;
    WireGuard wireGuard;
};

// In the order of `Picture`.
constexpr std::array drawings{
    Drawing{"disconnected"_L1, Mullvad::Off, WireGuard::Off},
    Drawing{"wireguard"_L1, Mullvad::Off, WireGuard::Connected},
    Drawing{"wireguard-error"_L1, Mullvad::Off, WireGuard::Error},
    Drawing{"mullvad"_L1, Mullvad::Connected, WireGuard::Off},
    Drawing{"both"_L1, Mullvad::Connected, WireGuard::Connected},
    Drawing{"mullvad-wireguard-error"_L1, Mullvad::Connected, WireGuard::Error},
    Drawing{"frozen"_L1, Mullvad::Frozen, WireGuard::Off},
    Drawing{"frozen-wireguard"_L1, Mullvad::Frozen, WireGuard::Connected},
    Drawing{"frozen-wireguard-error"_L1, Mullvad::Frozen, WireGuard::Error},
};

constexpr qreal softEdge = 0.16;

const Drawing &drawing(Picture picture) {
    return drawings[static_cast<std::size_t>(picture)];
}

bool isConnecting(const State &state) {
    return state.established != state.destination;
}

int connections(Picture picture) {
    const Drawing &shown = drawing(picture);
    return (shown.mullvad == Mullvad::Connected ? 1 : 0) +
           (shown.wireGuard == WireGuard::Connected ? 1 : 0);
}

qreal bandStart(Band band) {
    return band == Band::BottomHalf ? 0.5 : 0;
}

} // namespace

QString fileName(Picture picture) {
    return drawing(picture).fileName;
}

Transition transition(const State &previous, const State &next) {
    // A changed connecting target, or a reconnect, starts from what is established.
    const bool restart =
        isConnecting(next) && (isConnecting(previous) || previous.established == next.destination);
    const Picture from = restart ? next.established : previous.established;
    const Picture to = next.destination;
    return {from, to, isConnecting(next) ? Mode::Loop : Mode::Once, wipeDirection(from, to),
            wipeBand(from, to)};
}

bool shouldKeepWipe(const Transition &active, const Transition &next) {
    return active.to == next.to && active.direction == next.direction && next.mode == Mode::Once;
}

Band wipeBand(Picture from, Picture to) {
    const auto isFrozen = [](Picture picture) {
        return drawing(picture).mullvad == Mullvad::Frozen;
    };
    return isFrozen(from) != isFrozen(to) ? Band::FullHeight : Band::BottomHalf;
}

Direction wipeDirection(Picture from, Picture to) {
    const int change = connections(to) - connections(from);
    if (change != 0)
        return change < 0 ? Direction::TopToBottom : Direction::BottomToTop;
    const bool wilts = drawing(to).wireGuard == WireGuard::Error;
    const bool clearsError =
        drawing(from).wireGuard == WireGuard::Error && drawing(to).wireGuard == WireGuard::Off;
    return wilts || clearsError ? Direction::TopToBottom : Direction::BottomToTop;
}

Mask revealMask(qreal progress, Direction direction, Band band) {
    const qreal first = bandStart(band);
    const qreal span = 1 - first;
    const qreal feather = softEdge * span;
    const qreal distance = qBound(0.0, progress, 1.0) * (span + feather);
    const qreal start =
        direction == Direction::BottomToTop ? 1 - distance : first + distance - feather;
    return {start, start + feather};
}

qreal revealedAt(qreal height, qreal progress, Direction direction, Band band) {
    if (height < bandStart(band))
        return 0;
    const Mask mask = revealMask(progress, direction, band);
    const qreal below = qBound(0.0, (height - mask.start) / (mask.end - mask.start), 1.0);
    return direction == Direction::BottomToTop ? below : 1 - below;
}

Wipe::Wipe(Picture picture) : m_state{picture, picture}, m_transition{picture, picture} {}

void Wipe::show(const State &state, bool reducedMotion) {
    const Transition next = transition(m_state, state);
    m_state = state;
    if (!isFinished() && !reducedMotion && shouldKeepWipe(m_transition, next)) {
        m_transition.mode = Mode::Once;
        return;
    }
    m_transition = next;
    m_progress = next.from == next.to || reducedMotion ? 1 : 0;
}

void Wipe::advance(int elapsed) {
    const qreal next = m_progress + static_cast<qreal>(elapsed) / wipeDuration;
    m_progress = m_transition.mode == Mode::Loop && next >= 1 ? 0 : qMin(next, 1.0);
}

} // namespace krtek::mascot
