// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "catalog.h"
#include "private-networks/types.h"

namespace krtek::networks {

// Why a configuration could not be read.
QString importErrorText(const ImportError &error, const Catalog &catalog);

// The service has dropped the draft, so only a new import can work. After any other error it still has it.
bool isDraftGone(const ImportError &error);
// Why the reviewed import was not saved.
QString importSaveErrorText(const ImportError &error, const Catalog &catalog);

// Host and port. An IPv6 address needs brackets to tell them apart.
QString endpointText(const QString &host, uint port);

// The names of the settings that the service left out, each once.
QStringList ignoredSettings(const QList<IgnoredSetting> &ignored);

} // namespace krtek::networks
