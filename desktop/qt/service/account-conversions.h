// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account-state.h"
#include "call-error.h"
#include "rpc-types.h"

namespace krtek::service {

// Nothing if the service left out when the device was added.
std::optional<account::Device> readDevice(const rpc::Device &device);
std::optional<QList<account::Device>> readDevices(const QList<rpc::Device> &devices);
std::optional<account::DeviceList> readDeviceList(const rpc::RemoveDeviceEvent &event);

std::optional<account::DeviceState> readDeviceState(const rpc::DeviceState &state);
std::optional<account::DeviceEvent> readDeviceEvent(const rpc::DeviceEvent &event);

// The event that this state would have come with.
account::DeviceEvent deviceEventFor(const account::DeviceState &state);

std::optional<QDateTime> readExpiry(const rpc::AccountData &data);
std::optional<account::Voucher> readVoucher(const rpc::VoucherSubmission &submission);

account::LoginError loginError(const CallError &error);
account::AccountDataError accountDataError(const CallError &error);
account::VoucherError voucherError(const CallError &error);
account::DeletionError deletionError(const CallError &error);

} // namespace krtek::service
