// SPDX-License-Identifier: GPL-3.0-or-later
// The calls about the account, its devices, and the tunnel of Mullvad.
#include "account-conversions.h"
#include "daemon-client-calls.h"
#include "tunnel-conversions.h"

namespace krtek::service {

using google::protobuf::BoolValue;
using google::protobuf::StringValue;

DaemonClient::Answer<Done> DaemonClient::connectTunnel() {
    return m_calls->tell<BoolValue>(&Management::ConnectTunnel, Empty());
}

DaemonClient::Answer<Done> DaemonClient::disconnectTunnel(tunnel::DisconnectSource source) {
    return m_calls->tell<BoolValue>(&Management::DisconnectTunnel,
                                    toString(tunnel::sourceText(source)));
}

DaemonClient::Answer<Done> DaemonClient::reconnectTunnel() {
    return m_calls->tell<BoolValue>(&Management::ReconnectTunnel, Empty());
}

DaemonClient::Answer<tunnel::State> DaemonClient::getTunnelState() {
    return m_calls->askFor<rpc::TunnelState>(&Management::GetTunnelState, Empty(), readTunnelState);
}

DaemonClient::Answer<QString> DaemonClient::createAccount() {
    return m_calls->askText(&Management::CreateNewAccount);
}

DaemonClient::Answer<Done, account::LoginError> DaemonClient::login(const QString &accountNumber) {
    return m_calls->tell(&Management::LoginAccount, toString(accountNumber), loginError);
}

DaemonClient::Answer<Done> DaemonClient::logout(account::LogoutSource source) {
    return m_calls->tell(&Management::LogoutAccount, toString(account::sourceText(source)));
}

DaemonClient::Answer<QDateTime, account::AccountDataError>
DaemonClient::getExpiry(const QString &accountNumber) {
    return m_calls->ask<rpc::AccountData>(
        &Management::GetAccountData, toString(accountNumber),
        [](const rpc::AccountData &data) -> Result<QDateTime, account::AccountDataError> {
            const auto expiry = readExpiry(data);
            if (!expiry)
                return account::AccountDataError::Communication;
            return *expiry;
        },
        accountDataError);
}

DaemonClient::Answer<QString> DaemonClient::getAccountHistory() {
    return m_calls->askFor<rpc::AccountHistory>(
        &Management::GetAccountHistory, Empty(), [](const rpc::AccountHistory &history) {
            return std::optional(
                valueOf(history, &rpc::AccountHistory::hasNumber, &rpc::AccountHistory::number)
                    .value());
        });
}

DaemonClient::Answer<Done> DaemonClient::clearAccountHistory() {
    return m_calls->tell(&Management::ClearAccountHistory, Empty());
}

DaemonClient::Answer<QString> DaemonClient::getWwwAuthToken() {
    return m_calls->askText(&Management::GetWwwAuthToken);
}

DaemonClient::Answer<account::Voucher, account::VoucherError>
DaemonClient::submitVoucher(const QString &code) {
    return m_calls->ask<rpc::VoucherSubmission>(
        &Management::SubmitVoucher, toString(code),
        [](const rpc::VoucherSubmission &from) -> Result<account::Voucher, account::VoucherError> {
            const auto voucher = readVoucher(from);
            if (!voucher)
                return account::VoucherError::Failed;
            return *voucher;
        },
        voucherError);
}

DaemonClient::Answer<Done, account::DeletionError>
DaemonClient::deleteAccount(const QString &confirmedNumber) {
    return m_calls->tell(&Management::DeleteAccount, toString(confirmedNumber), deletionError);
}

DaemonClient::Answer<account::DeviceState> DaemonClient::getDevice() {
    return m_calls->askFor<rpc::DeviceState>(&Management::GetDevice, Empty(), readDeviceState);
}

DaemonClient::Answer<Done> DaemonClient::updateDevice() {
    return m_calls->tell(&Management::UpdateDevice, Empty());
}

DaemonClient::Answer<QList<account::Device>>
DaemonClient::listDevices(const QString &accountNumber) {
    return m_calls->askFor<rpc::DeviceList>(
        &Management::ListDevices, toString(accountNumber),
        [](const rpc::DeviceList &list) { return readDevices(list.devices()); });
}

DaemonClient::Answer<Done> DaemonClient::removeDevice(const QString &accountNumber,
                                                      const QString &deviceId) {
    rpc::DeviceRemoval removal;
    removal.setAccountNumber(accountNumber);
    removal.setDeviceId(deviceId);
    return m_calls->tell(&Management::RemoveDevice, removal);
}

} // namespace krtek::service
