// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

namespace krtek {

QString withCapital(const QString &text);
// "happy mole" is shown as "Happy Mole".
QString deviceNameText(const QString &name);

} // namespace krtek
