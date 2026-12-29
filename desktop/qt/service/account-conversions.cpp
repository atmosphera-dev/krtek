// SPDX-License-Identifier: GPL-3.0-or-later
#include "account-conversions.h"

#include <QTimeZone>

namespace krtek::service {
namespace {

QDateTime readTimestamp(const google::protobuf::Timestamp &timestamp) {
    return QDateTime::fromMSecsSinceEpoch(
        timestamp.seconds() * 1000 + timestamp.nanos() / 1'000'000, QTimeZone::UTC);
}

account::DeviceEventCause readCause(rpc::DeviceEvent::Cause cause) {
    using From = rpc::DeviceEvent::Cause;
    switch (cause) {
    case From::LOGGED_IN:
        return account::DeviceEventCause::LoggedIn;
    case From::LOGGED_OUT:
        return account::DeviceEventCause::LoggedOut;
    case From::REVOKED:
        return account::DeviceEventCause::Revoked;
    case From::UPDATED:
        return account::DeviceEventCause::Updated;
    case From::ROTATED_KEY:
        return account::DeviceEventCause::RotatedKey;
    }
    return account::DeviceEventCause::Unknown;
}

} // namespace

std::optional<account::Device> readDevice(const rpc::Device &device) {
    if (!device.hasCreated())
        return {};
    return account::Device{
        .id = device.id_proto(), .name = device.name(), .created = readTimestamp(device.created())};
}

std::optional<QList<account::Device>> readDevices(const QList<rpc::Device> &from) {
    QList<account::Device> devices;
    for (const auto &each : from) {
        const auto device = readDevice(each);
        if (!device)
            return {};
        devices << *device;
    }
    return devices;
}

std::optional<account::DeviceList> readDeviceList(const rpc::RemoveDeviceEvent &event) {
    const auto devices = readDevices(event.newDeviceList());
    if (!devices)
        return {};
    return account::DeviceList{.accountNumber = event.accountNumber(), .devices = *devices};
}

std::optional<account::DeviceState> readDeviceState(const rpc::DeviceState &from) {
    using State = rpc::DeviceState::State;
    account::DeviceState state;
    switch (from.state()) {
    case State::LOGGED_IN:
        if (!from.hasDevice())
            return {};
        state.login = account::Login::LoggedIn;
        state.accountNumber = from.device().accountNumber();
        if (from.device().hasDevice()) {
            state.device = readDevice(from.device().device());
            if (!state.device)
                return {};
        }
        break;
    case State::LOGGED_OUT:
        state.login = account::Login::LoggedOut;
        break;
    case State::REVOKED:
        state.login = account::Login::Revoked;
        break;
    }
    return state;
}

std::optional<account::DeviceEvent> readDeviceEvent(const rpc::DeviceEvent &event) {
    if (!event.hasNewState())
        return {};
    const auto state = readDeviceState(event.newState());
    if (!state)
        return {};
    return account::DeviceEvent{.cause = readCause(event.cause()), .state = *state};
}

account::DeviceEvent deviceEventFor(const account::DeviceState &state) {
    using enum account::DeviceEventCause;
    switch (state.login) {
    case account::Login::LoggedIn:
        return {.cause = LoggedIn, .state = state};
    case account::Login::LoggedOut:
        return {.cause = LoggedOut, .state = state};
    case account::Login::Revoked:
        return {.cause = Revoked, .state = state};
    case account::Login::Unknown:
        break;
    }
    return {.cause = Unknown, .state = state};
}

std::optional<QDateTime> readExpiry(const rpc::AccountData &data) {
    return data.hasExpiry() ? std::optional(readTimestamp(data.expiry())) : std::nullopt;
}

std::optional<account::Voucher> readVoucher(const rpc::VoucherSubmission &submission) {
    if (submission.secondsAdded() == 0 || !submission.hasNewExpiry())
        return {};
    return account::Voucher{.newExpiry = readTimestamp(submission.newExpiry()),
                            .secondsAdded = qint64(submission.secondsAdded())};
}

account::LoginError loginError(const CallError &error) {
    switch (error.code) {
    case StatusCode::ResourceExhausted:
        return account::LoginError::TooManyDevices;
    case StatusCode::Unauthenticated:
        return account::LoginError::InvalidAccount;
    default:
        return account::LoginError::Communication;
    }
}

account::AccountDataError accountDataError(const CallError &error) {
    return error.code == StatusCode::Unauthenticated ? account::AccountDataError::InvalidAccount
                                                     : account::AccountDataError::Communication;
}

account::VoucherError voucherError(const CallError &error) {
    switch (error.code) {
    case StatusCode::NotFound:
        return account::VoucherError::Invalid;
    case StatusCode::ResourceExhausted:
        return account::VoucherError::AlreadyUsed;
    default:
        return account::VoucherError::Failed;
    }
}

account::DeletionError deletionError(const CallError &error) {
    switch (error.code) {
    case StatusCode::InvalidArgument:
        return account::DeletionError::NumberDiffers;
    case StatusCode::DeadlineExceeded:
        return account::DeletionError::MayBeDeleted;
    case StatusCode::Unavailable:
        return account::DeletionError::Unreachable;
    default:
        return account::DeletionError::Failed;
    }
}

} // namespace krtek::service
