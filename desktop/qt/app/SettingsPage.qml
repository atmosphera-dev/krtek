// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property SettingsController controller

    title: Tr.now.text("settings-view", "Settings")

    SettingsGroup {
        title: "Mullvad"
        entries: root.controller.mullvad
        onOpened: key => root.controller.open(key)
    }

    SettingsGroup {
        title: "WireGuard"
        entries: root.controller.wireGuard
        onOpened: key => root.controller.open(key)
    }

    SettingsGroup {
        title: Tr.now.text("settings-view", "VPN")
        entries: root.controller.vpn
        onOpened: key => root.controller.open(key)
    }

    SettingsGroup {
        title: Tr.now.text("settings-view", "Tools")
        entries: root.controller.tools
        onOpened: key => root.controller.open(key)
    }

    SettingsGroup {
        title: Tr.now.text("settings-view", "Application")
        entries: root.controller.application
        onOpened: key => root.controller.open(key)
    }

    SettingsGroup {
        entries: root.controller.support
        onOpened: key => root.controller.open(key)
    }

    ColumnLayout {
        spacing: Theme.sectionGap

        ActionButton {
            kind: ActionButton.OutlinedDanger
            text: root.controller.quitDisconnects ? Tr.now.text("", "Disconnect & quit") : Tr.now.text("", "Quit")
            enabled: root.controller.canQuit
            onClicked: root.controller.quit()
        }

        // Its gap is always there.
        Note {
            Layout.preferredHeight: text === "" ? 0 : implicitHeight
            text: root.controller.quitProblem
            color: Theme.nosePink
            Accessible.ignored: text === ""
            Accessible.role: Accessible.AlertMessage
            Accessible.name: text
        }
    }
}
