// SPDX-License-Identifier: GPL-3.0-or-later
// The calls about settings, servers, API access, split tunneling and versions.
#include "daemon-client-calls.h"
#include "relay-conversions.h"
#include "settings-conversions.h"
#include "version-conversions.h"

namespace krtek::service {

using google::protobuf::BoolValue;
using google::protobuf::StringValue;

DaemonClient::Answer<settings::Settings> DaemonClient::getSettings() {
    return m_calls->askFor<rpc::Settings>(
        &Management::GetSettings, Empty(),
        [&policies = m_calls->policies](const rpc::Settings &settings) {
            return readSettings(settings, policies.remember(settings));
        });
}

DaemonClient::Answer<Done> DaemonClient::setAllowLan(bool on) {
    return m_calls->tell(&Management::SetAllowLan, toBool(on));
}

DaemonClient::Answer<Done> DaemonClient::setShowBetaReleases(bool on) {
    return m_calls->tell(&Management::SetShowBetaReleases, toBool(on));
}

DaemonClient::Answer<Done> DaemonClient::setLockdownMode(bool on) {
    return m_calls->tell(&Management::SetLockdownMode, toBool(on));
}

DaemonClient::Answer<Done> DaemonClient::setAutoConnect(bool on) {
    return m_calls->tell(&Management::SetAutoConnect, toBool(on));
}

DaemonClient::Answer<Done> DaemonClient::setEnableIpv6(bool on) {
    return m_calls->tell(&Management::SetEnableIpv6, toBool(on));
}

DaemonClient::Answer<Done> DaemonClient::setDaita(bool on) {
    return m_calls->tell(&Management::SetEnableDaita, toBool(on));
}

DaemonClient::Answer<Done> DaemonClient::setEnableRecents(bool on) {
    return m_calls->tell(&Management::SetEnableRecents, toBool(on));
}

DaemonClient::Answer<Done> DaemonClient::setQuantumResistant(bool on) {
    using State = rpc::QuantumResistantState::State;
    rpc::QuantumResistantState state;
    state.setState(on ? State::ON : State::OFF);
    return m_calls->tell(&Management::SetQuantumResistantTunnel, state);
}

DaemonClient::Answer<Done> DaemonClient::setMtu(uint mtu) {
    google::protobuf::UInt32Value value;
    value.setValue(mtu);
    return m_calls->tell(&Management::SetWireguardMtu, value);
}

DaemonClient::Answer<Done> DaemonClient::setDnsOptions(const settings::DnsOptions &options) {
    return m_calls->tell(&Management::SetDnsOptions, writeDnsOptions(options));
}

DaemonClient::Answer<Done> DaemonClient::setRelayChoice(const settings::RelayChoice &choice) {
    return m_calls->tell(&Management::SetRelaySettings, writeRelayChoice(choice));
}

DaemonClient::Answer<Done> DaemonClient::setObfuscation(const settings::Obfuscation &obfuscation) {
    return m_calls->tell(&Management::SetObfuscationSettings, writeObfuscation(obfuscation));
}

DaemonClient::Answer<Done> DaemonClient::applyJsonSettings(const QString &json) {
    return m_calls->tell(&Management::ApplyJsonSettings, toString(json));
}

DaemonClient::Answer<Done> DaemonClient::clearRelayOverrides() {
    return m_calls->tell(&Management::ClearAllRelayOverrides, Empty());
}

DaemonClient::Answer<QList<settings::Migration>> DaemonClient::getMigrations() {
    return m_calls->askFor<rpc::SplitFilterMigration>(
        &Management::GetMigrationEvent, Empty(), [](const rpc::SplitFilterMigration &migration) {
            return std::optional(readMigrations(migration));
        });
}

DaemonClient::Answer<Done> DaemonClient::clearMigrations() {
    return m_calls->tell(&Management::ClearMigrationMessage, Empty());
}

DaemonClient::Answer<relays::RelayList> DaemonClient::getRelayList() {
    return m_calls->askFor<rpc::RelayList>(
        &Management::GetRelayLocations, Empty(),
        [](const rpc::RelayList &list) { return std::optional(readRelayList(list)); });
}

DaemonClient::Answer<relays::Partitions> DaemonClient::partitionRelays(const relays::Query &query) {
    return m_calls->askFor<selector::RelayPartitions>(
        &Selector::PartitionRelays, writeQuery(query),
        [](const selector::RelayPartitions &partitions) {
            return std::optional(readPartitions(partitions));
        });
}

DaemonClient::Answer<Done, settings::NameError>
DaemonClient::createCustomList(const relays::CustomList &list) {
    return m_calls->tell<StringValue>(&Management::CreateCustomList, writeNewCustomList(list),
                                      nameError);
}

DaemonClient::Answer<Done, settings::NameError>
DaemonClient::updateCustomList(const relays::CustomList &list) {
    return m_calls->tell(&Management::UpdateCustomList, writeCustomList(list), nameError);
}

DaemonClient::Answer<Done> DaemonClient::deleteCustomList(const QString &id) {
    return m_calls->tell(&Management::DeleteCustomList, toString(id));
}

DaemonClient::Answer<QString, settings::NameError>
DaemonClient::addAccessMethod(const settings::AccessMethod &method) {
    return m_calls->ask<rpc::UUID>(
        &Management::AddApiAccessMethod, writeNewAccessMethod(method),
        [](const rpc::UUID &id) -> Result<QString, settings::NameError> { return id.value(); },
        nameError);
}

DaemonClient::Answer<Done, settings::NameError>
DaemonClient::updateAccessMethod(const settings::AccessMethod &method) {
    return m_calls->tell(&Management::UpdateApiAccessMethod, writeAccessMethod(method), nameError);
}

DaemonClient::Answer<Done> DaemonClient::removeAccessMethod(const QString &id) {
    return m_calls->tell(&Management::RemoveApiAccessMethod, toUuid(id));
}

DaemonClient::Answer<Done> DaemonClient::useAccessMethod(const QString &id) {
    return m_calls->tell(&Management::SetApiAccessMethod, toUuid(id));
}

DaemonClient::Answer<settings::AccessMethod> DaemonClient::getCurrentAccessMethod() {
    return m_calls->askFor<rpc::AccessMethodSetting>(&Management::GetCurrentApiAccessMethod,
                                                     Empty(), readAccessMethod);
}

DaemonClient::Answer<bool> DaemonClient::testAccessMethod(const QString &id) {
    return m_calls->askFor<BoolValue>(
        &Management::TestApiAccessMethodById, toUuid(id),
        [](const BoolValue &works) { return std::optional(works.value()); });
}

DaemonClient::Answer<bool> DaemonClient::testProxy(const settings::Proxy &proxy) {
    return m_calls->askFor<BoolValue>(
        &Management::TestCustomApiAccessMethod, writeProxy(proxy),
        [](const BoolValue &works) { return std::optional(works.value()); });
}

DaemonClient::Answer<QStringList> DaemonClient::getShadowsocksCiphers() {
    return m_calls->askFor<rpc::Shadowsocks::Ciphers>(
        &Management::ShadowsocksCiphers, Empty(), [](const rpc::Shadowsocks::Ciphers &ciphers) {
            QStringList names;
            for (const auto &cipher : ciphers.ciphers())
                names << cipher.name();
            return std::optional(names);
        });
}

DaemonClient::Answer<bool> DaemonClient::isSplitTunnelSupported() {
    return m_calls->askBool(&Management::SplitTunnelIsSupported);
}

DaemonClient::Answer<Done> DaemonClient::addSplitTunnelApp(const QString &path) {
    return m_calls->tell(&Management::AddSplitTunnelApp, toString(path));
}

DaemonClient::Answer<Done> DaemonClient::removeSplitTunnelApp(const QString &path) {
    return m_calls->tell(&Management::RemoveSplitTunnelApp, toString(path));
}

DaemonClient::Answer<Done> DaemonClient::setSplitTunnel(bool on) {
    return m_calls->tell(&Management::SetSplitTunnelState, toBool(on));
}

DaemonClient::Answer<bool> DaemonClient::needsFullDiskPermissions() {
    return m_calls->askBool(&Management::NeedFullDiskPermissions);
}

DaemonClient::Answer<Done> DaemonClient::checkVolumes() {
    return m_calls->tell(&Management::CheckVolumes, Empty());
}

DaemonClient::Answer<QString> DaemonClient::getCurrentVersion() {
    return m_calls->askText(&Management::GetCurrentVersion);
}

DaemonClient::Answer<versions::VersionInfo> DaemonClient::getVersionInfo() {
    return m_calls->askFor<rpc::AppVersionInfo>(
        &Management::GetVersionInfo, Empty(),
        [](const rpc::AppVersionInfo &info) { return std::optional(readVersionInfo(info)); });
}

DaemonClient::Answer<bool> DaemonClient::isPerformingPostUpgrade() {
    return m_calls->askBool(&Management::IsPerformingPostUpgrade);
}

DaemonClient::Answer<Done> DaemonClient::prepareRestart(bool quit) {
    return m_calls->tell(&Management::PrepareRestartV2, toBool(quit));
}

DaemonClient::Answer<Done> DaemonClient::startUpgrade() {
    return m_calls->tell(&Management::AppUpgrade, Empty());
}

DaemonClient::Answer<Done> DaemonClient::abortUpgrade() {
    return m_calls->tell(&Management::AppUpgradeAbort, Empty());
}

DaemonClient::Answer<QString> DaemonClient::getUpgradeCacheFolder() {
    return m_calls->askText(&Management::GetAppUpgradeCacheDir);
}

} // namespace krtek::service
