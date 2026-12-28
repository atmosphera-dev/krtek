// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "call-error.h"
#include "rpc-types.h"
#include "settings-state.h"

namespace krtek::service {

// Nothing if parts are missing that every service sends. `snapshot` names the stored settings of the
// private networks, see PolicyStore.
std::optional<settings::Settings> readSettings(const rpc::Settings &settings, quint64 snapshot);

rpc::RelaySettings writeRelayChoice(const settings::RelayChoice &choice);
rpc::ObfuscationSettings writeObfuscation(const settings::Obfuscation &obfuscation);
rpc::DnsOptions writeDnsOptions(const settings::DnsOptions &options);

// Nothing without an id or a method.
std::optional<settings::AccessMethod> readAccessMethod(const rpc::AccessMethodSetting &setting);
rpc::AccessMethodSetting writeAccessMethod(const settings::AccessMethod &method);
rpc::NewAccessMethodSetting writeNewAccessMethod(const settings::AccessMethod &method);
rpc::CustomProxy writeProxy(const settings::Proxy &proxy);

// Empty if the settings were not changed, or if the user has been told already.
QList<settings::Migration> readMigrations(const rpc::SplitFilterMigration &migration);

settings::NameError nameError(const CallError &error);

} // namespace krtek::service
