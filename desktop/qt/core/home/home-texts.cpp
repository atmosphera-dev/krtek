// SPDX-License-Identifier: GPL-3.0-or-later
#include "home/home-texts.h"

#include "home/mullvad-rows.h"

namespace krtek::home {

QString statusText(Status status, const Catalog &catalog) {
    switch (status) {
    case Status::Connected:
        return catalog.text(translatable("", "Connected"));
    case Status::Connecting:
        return catalog.text(translatable("", "Connecting..."));
    case Status::Disconnected:
        return catalog.text(translatable("", "Disconnected"));
    case Status::Disconnecting:
        return catalog.text(translatable("", "Disconnecting..."));
    case Status::Blocking:
        return catalog.text(translatable("", "Blocking..."));
    case Status::Blocked:
        return catalog.text(translatable("home-view", "Blocked"));
    case Status::Error:
        return catalog.text(translatable("", "FAILED TO CONNECT"));
    case Status::WaitingForMullvad:
        return catalog.text(translatable("home-view", "Waiting for Mullvad"));
    case Status::WaitingForNetwork:
        return catalog.text(translatable("home-view", "Waiting for network"));
    case Status::Paused:
        return catalog.text(translatable("home-view", "Paused"));
    case Status::Unprotected:
        return catalog.text(translatable("home-view", "Not protected"));
    }
    Q_UNREACHABLE_RETURN({});
}

QString namesText(Names names) {
    switch (names) {
    case Names::Nothing:
        return {};
    case Names::Mullvad:
        return mullvadName;
    case Names::WireGuard:
        return wireGuardName;
    case Names::Both:
        return QStringLiteral("%1 + %2").arg(mullvadName, wireGuardName);
    }
    Q_UNREACHABLE_RETURN({});
}

QString noteText(TrafficNote note, const Catalog &catalog) {
    switch (note) {
    case TrafficNote::Nothing:
        return {};
    case TrafficNote::Direct:
        return catalog.text(translatable("home-view", "Other traffic goes out directly."));
    case TrafficNote::Lockdown:
        return catalog.text(
            translatable("home-view", "Other traffic is blocked: Lockdown mode is on."));
    }
    Q_UNREACHABLE_RETURN({});
}

QString tableProblemText(networks::MullvadTableProblem problem, const Catalog &catalog) {
    switch (problem) {
    case networks::MullvadTableProblem::Refused:
        return catalog.text(translatable("home-view", "The system refused the firewall, so nothing "
                                                      "is blocked. Krtek keeps trying."));
    case networks::MullvadTableProblem::OwnedByAnother:
        return catalog.text(translatable(
            "home-view", "Another program has taken over Krtek’s firewall table, so nothing is "
                         "blocked. Krtek blocks again when that program lets it go."));
    }
    Q_UNREACHABLE_RETURN({});
}

QString mullvadActionProblemText(MullvadAction action, const Catalog &catalog) {
    switch (action) {
    case MullvadAction::Connect:
        return catalog.text(translatable(
            "home-view", "Krtek’s service does not answer. Mullvad may still be off."));
    case MullvadAction::Disconnect:
        return catalog.text(
            translatable("home-view", "Krtek’s service does not answer. Mullvad may still be on."));
    case MullvadAction::Reconnect:
        return catalog.text(translatable(
            "home-view", "Krtek’s service does not answer. Mullvad may not have reconnected."));
    }
    Q_UNREACHABLE_RETURN({});
}

QString loginUnblocksText(const Catalog &catalog) {
    return catalog.text(translatable("device-management",
                                     "Going to login will unblock the Internet on this device."));
}

ColoredText mullvadRowText(Status status, Access access, const Catalog &catalog) {
    switch (accountProblem(status, access)) {
    case AccountProblem::OutOfTime:
        return {catalog.text(translatable("connect-view", "Out of time")), Tone::Negative};
    case AccountProblem::DeviceRemoved:
        return {catalog.text(translatable("device-management", "Device is inactive")),
                Tone::Negative};
    case AccountProblem::Nothing:
        return {statusText(status, catalog), toneOf(status)};
    }
    Q_UNREACHABLE_RETURN({});
}

ColoredText wireGuardRowText(Status status, const QString &pausedText, const Catalog &catalog) {
    const bool saysWhere = status == Status::Paused && !pausedText.isEmpty();
    return {saysWhere ? pausedText : statusText(status, catalog), toneOf(status)};
}

} // namespace krtek::home
