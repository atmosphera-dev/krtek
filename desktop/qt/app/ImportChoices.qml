// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

// The ways to add a tunnel.
WireGuardStep {
    id: root

    required property WireGuardController controller

    Note {
        text: Tr.now.text("wireguard-tunnel-feature", "No WireGuard tunnel yet. Add one from a configuration file, an Amnezia link, a QR code, or by hand.")
    }

    Section {
        title: Tr.now.text("home-view", "Add %(wireguard)s tunnel", { wireguard: "WireGuard" })

        Group {
            Accessible.name: ""

            ActionRow {
                iconName: "content-paste"
                title: Tr.now.text("wireguard-tunnel-feature", "Paste configuration or link")
                opensPage: true
                enabled: root.controller.canImport
                onClicked: root.controller.paste()
            }

            ActionRow {
                iconName: "description"
                title: Tr.now.text("wireguard-tunnel-feature", "Choose .conf or .vpn file")
                subtitle: Tr.now.text("wireguard-tunnel-feature", "Or a picture of a QR code")
                opensPage: true
                enabled: root.controller.canImport
                onClicked: root.controller.chooseFile()
            }

            ActionRow {
                iconName: "edit"
                title: Tr.now.text("wireguard-tunnel-feature", "Enter manually")
                opensPage: true
                enabled: root.controller.canImport
                onClicked: root.controller.enterManually()
            }
        }

        Note {
            visible: text !== ""
            text: root.controller.note
            Accessible.role: Accessible.StaticText
            Accessible.name: text
        }
    }
}
