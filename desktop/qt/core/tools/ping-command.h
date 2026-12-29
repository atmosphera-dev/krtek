// SPDX-License-Identifier: GPL-3.0-or-later
// The system's program `ping`, for one packet that waits two seconds for its reply.
#pragma once

#include "tools/tool-calls.h"

#include <QStringList>

namespace krtek::tools {

// Nothing for what isn't a numeric address: only those may reach a command line.
std::optional<QStringList> pingArguments(const QString &target);

// `output` is in English.
PingProbe readPingOutput(bool succeeded, const QString &output);

} // namespace krtek::tools
