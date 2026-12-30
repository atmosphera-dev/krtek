// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

EditorPage {
    id: root

    required property AutoSwitchController controller
    readonly property bool conditionsLocked: !controller.state.isEnabled || controller.isSaving

    editor: controller
    title: Tr.now.text("wireguard-tunnel-feature", "Auto-switch WireGuard")

    Group {
        SwitchRow {
            title: Tr.now.text("wireguard-tunnel-feature", "Enable conditional switching")
            wraps: true
            on: root.controller.state.isEnabled
            enabled: !root.controller.isSaving
            onChangeRequested: on => root.controller.setEnabled(on)
        }
    }

    ChoiceGroup {
        label: Tr.now.text("wireguard-tunnel-feature", "Auto-switch WireGuard")
        enabled: !root.conditionsLocked
        choices: [
            {
                value: Networks.ConditionMode.PauseOnMatch,
                title: Tr.now.text("wireguard-tunnel-feature", "Pause on matching networks"),
                help: Tr.now.text("wireguard-tunnel-feature", "Pause WireGuard here and connect everywhere else.")
            },
            {
                value: Networks.ConditionMode.ConnectOnlyOnMatch,
                title: Tr.now.text("wireguard-tunnel-feature", "Connect only on matching networks"),
                help: Tr.now.text("wireguard-tunnel-feature", "Run WireGuard only on a matching Wi-Fi or IP range.")
            }
        ]
        value: root.controller.state.mode
        onChosen: mode => root.controller.chooseMode(mode)
    }

    ColumnLayout {
        Layout.fillWidth: true
        spacing: Theme.sectionGap

        Heading {
            text: Tr.now.text("wireguard-tunnel-feature", "Matching conditions")
            opacity: live.opacity
        }

        Note {
            text: Tr.now.text("wireguard-tunnel-feature", "Any one match is enough.")
            opacity: live.opacity
        }

        // It always has room for its three lines, so what is below never moves when the network changes.
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 106
            radius: Theme.radius
            color: Theme.panel
            border.color: Theme.edge

            ColumnLayout {
                id: live

                anchors.top: parent.top
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.margins: 17
                anchors.topMargin: 13
                spacing: 0
                opacity: root.controller.state.isEnabled ? 1 : Theme.dimmed

                LineText {
                    Layout.fillWidth: true
                    Layout.bottomMargin: 6
                    look: Theme.body
                    text: root.controller.state.network
                }

                LiveLine {
                    text: root.controller.state.live
                }

                // About the conditions, which do nothing while they are off.
                LiveLine {
                    text: root.controller.state.isEnabled ? root.controller.state.future : ""
                }
            }
        }
    }

    ConditionList {
        title: Tr.now.text("wireguard-tunnel-feature", "Wi-Fi networks (SSID)")
        entries: root.controller.wifiNames
        label: Tr.now.text("wireguard-tunnel-feature", "Wi-Fi name")
        typed: root.controller.state.typedWifi
        problemText: root.controller.state.wifiProblem
        addCurrentText: root.controller.state.addWifiText
        canAddCurrent: root.controller.state.canAddWifi
        dimmed: !root.controller.state.isEnabled
        locked: root.conditionsLocked
        onEdited: text => root.controller.typeWifiName(text)
        onAddRequested: root.controller.addWifiName()
        onAddCurrentRequested: root.controller.addCurrentWifi()
        onRemoveRequested: key => root.controller.removeWifiName(key)
    }

    ConditionList {
        title: Tr.now.text("wireguard-tunnel-feature", "DHCP IP ranges (CIDR)")
        entries: root.controller.addressRanges
        label: Tr.now.text("wireguard-tunnel-feature", "IP range")
        typed: root.controller.state.typedRange
        problemText: root.controller.state.rangeProblem
        addCurrentText: root.controller.state.addRangeText
        canAddCurrent: root.controller.state.canAddRange
        dimmed: !root.controller.state.isEnabled
        locked: root.conditionsLocked
        onEdited: text => root.controller.typeRange(text)
        onAddRequested: root.controller.addRange()
        onAddCurrentRequested: root.controller.addCurrentSubnet()
        onRemoveRequested: key => root.controller.removeRange(key)
    }

    // Read out when it changes.
    component LiveLine: LineText {
        Layout.fillWidth: true
        Accessible.role: Accessible.StaticText
        Accessible.name: text
        onTextChanged: changed => {
            if (changed !== "")
                Accessible.announce(changed);
        }
    }
}
