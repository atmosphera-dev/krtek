// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "rpc-types.h"
#include "version-info.h"

namespace krtek::service {

versions::VersionInfo readVersionInfo(const rpc::AppVersionInfo &info);
versions::UpgradeEvent readUpgradeEvent(const rpc::AppUpgradeEvent &event);

} // namespace krtek::service
