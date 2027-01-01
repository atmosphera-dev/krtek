// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "log-file.h"

namespace krtek::app {

// Everything that is logged while this lives also goes into the file. The console gets it as before. There
// can be only one object of this class.
class Logs {
public:
    explicit Logs(const QString &folder);
    ~Logs();
    Q_DISABLE_COPY_MOVE(Logs)

private:
    LogFile m_file;
};

} // namespace krtek::app
