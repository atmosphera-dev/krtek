// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "catalog.h"
#include "home/home-state.h"

namespace krtek::home {

// These names are the same in every language.
inline const QString mullvadName = QStringLiteral("Mullvad");
inline const QString wireGuardName = QStringLiteral("WireGuard");
inline const QString splitTunnelingName = QStringLiteral("Split tunneling");

QString statusText(Status status, const Catalog &catalog);
QString namesText(Names names);
QString noteText(TrafficNote note, const Catalog &catalog);
// That nothing is blocked, and why.
QString tableProblemText(networks::MullvadTableProblem problem, const Catalog &catalog);

enum class MullvadAction { Connect, Disconnect, Reconnect };
// Nothing but a service that is away can fail to do one of these. It may still do it later.
QString mullvadActionProblemText(MullvadAction action, const Catalog &catalog);
// The warning before a removed device gives up its connection.
QString loginUnblocksText(const Catalog &catalog);

struct ColoredText {
    QString text{};
    Tone tone = Tone::Negative;

    bool operator==(const ColoredText &) const = default;
};

// The line under "Mullvad", and the one under "WireGuard".
ColoredText mullvadRowText(Status status, Access access, const Catalog &catalog);
// `pausedText` says on which network, and is empty if nobody knows.
ColoredText wireGuardRowText(Status status, const QString &pausedText, const Catalog &catalog);

} // namespace krtek::home
