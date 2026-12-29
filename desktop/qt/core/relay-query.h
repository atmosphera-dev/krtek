// SPDX-License-Identifier: GPL-3.0-or-later
// The question which servers fit some settings, and the answer.
#pragma once

#include "settings-state.h"

namespace krtek::relays {

struct ExitQuery {
    LocationChoice location{};
    QStringList providers{};
    Ownership ownership = Ownership::Any;

    bool operator==(const ExitQuery &) const = default;
};

struct EntryQuery {
    ExitQuery general{};
    settings::Obfuscation obfuscation{};
    bool daita = false;
    std::optional<IpVersion> ipVersion{};

    bool operator==(const EntryQuery &) const = default;
};

enum class QueryKind { SingleHop, AutoHop, MultihopEntry, MultihopExit };

struct Query {
    QueryKind kind = QueryKind::SingleHop;
    EntryQuery entry{}; // the only server, or the first of two
    ExitQuery exit{};   // only for multihop

    bool operator==(const Query &) const = default;
};

struct Match {
    QString hostname{};
    bool needsOtherEntry = false;

    bool operator==(const Match &) const = default;
};

// Every reason that would have to go.
struct Discard {
    QString hostname{};
    bool inactive = false;
    bool location = false;
    bool providers = false;
    bool ownership = false;
    bool ipVersion = false;
    bool daita = false;
    bool obfuscation = false;
    bool port = false;
    bool conflictWithOtherHop = false;

    bool operator==(const Discard &) const = default;
};

struct Partitions {
    QList<Match> matches{};
    QList<Discard> discards{};

    bool operator==(const Partitions &) const = default;
};

} // namespace krtek::relays
