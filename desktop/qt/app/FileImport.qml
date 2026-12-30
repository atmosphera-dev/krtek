// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

// After a file that could not be used.
WireGuardStep {
    id: root

    required property WireGuardController controller

    function save() {
        controller.save();
    }

    saveText: Tr.now.text("wireguard-tunnel-feature", "Choose another file")

    PlainHeading {
        text: Tr.now.text("wireguard-tunnel-feature", "Choose .conf or .vpn file")
    }

    ReadingNote {
        reading: root.controller.isReading
    }
}
