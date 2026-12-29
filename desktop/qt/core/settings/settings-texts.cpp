// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings/settings-texts.h"

namespace krtek::settings {

QString onOrOffText(bool on, const Catalog &catalog) {
    return on ? catalog.text(translatable("", "On")) : catalog.text(translatable("", "Off"));
}

RelayChoice relayChoiceOf(const RelaySettings &relay) {
    const auto *choice = std::get_if<RelayChoice>(&relay);
    return choice ? *choice : RelayChoice();
}

} // namespace krtek::settings
