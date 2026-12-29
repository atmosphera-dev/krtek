// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

// Says that the service is reading what the user has given it.
LiveNote {
    required property bool reading

    text: reading ? Tr.now.text("wireguard-tunnel-feature", "Reading configuration...") : ""
}
