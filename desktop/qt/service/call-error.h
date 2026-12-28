// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QByteArray>
#include <QString>

namespace krtek::service {

// The codes of gRPC, and one for a call that could not be sent or whose connection was lost.
enum class StatusCode {
    NoConnection = -1,
    Ok = 0,
    Cancelled,
    Unknown,
    InvalidArgument,
    DeadlineExceeded,
    NotFound,
    AlreadyExists,
    PermissionDenied,
    ResourceExhausted,
    FailedPrecondition,
    Aborted,
    OutOfRange,
    Unimplemented,
    Internal,
    Unavailable,
    DataLoss,
    Unauthenticated,
};

struct CallError {
    StatusCode code = StatusCode::Unknown;
    QString message{};
    QByteArray details{}; // what the service added for programs

    bool operator==(const CallError &) const = default;
};

} // namespace krtek::service
