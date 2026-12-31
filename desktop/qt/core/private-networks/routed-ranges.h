// SPDX-License-Identifier: GPL-3.0-or-later
// The ranges that the WireGuard tunnel carries.
#pragma once

#include "private-networks/types.h"

namespace krtek::networks {

// A range around the tunnel's own address, for a profile that only has default routes.
std::optional<QString> suggestedRange(const QStringList &addresses);
QStringList initialRanges(const ImportPreview &preview);

// Shown for information; they can never be routed.
QStringList defaultRoutes(const QStringList &allowedIps);

// What is wrong with one field, which is nothing while it is empty.
MaybeProblem rangeProblem(const QString &text);
// Ranges may contain each other, but the same range can't also be a local rule.
MaybeProblem rangesProblem(const QStringList &ranges, const Policy &policy);

// The parts of the ranges that the tunnel can't carry, because the peer's allowed IPs leave them
// out. They are blocked all the same.
QStringList rangesOutside(const QStringList &ranges, const QStringList &allowedIps);

// The parts that are neither private nor link-local. They never go directly, because the router would send
// them to the internet.
QStringList publicParts(const QStringList &ranges);

// Whether these are the same ranges in the same order, however they are spelled.
bool sameRanges(const QStringList &a, const QStringList &b);

} // namespace krtek::networks
