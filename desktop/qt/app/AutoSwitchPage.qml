// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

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
            opacity: currentLines.opacity
        }

        Note {
            text: Tr.now.text("wireguard-tunnel-feature", "One group is enough, but everything in it has to match.")
            opacity: currentLines.opacity
        }

        // It always has room for its three lines, so what is below never moves when the network changes.
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 106
            radius: Theme.radius
            color: Theme.panel
            border.color: Theme.edge

            ColumnLayout {
                id: currentLines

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

    ColumnLayout {
        Layout.fillWidth: true
        spacing: Theme.sectionGap

        Repeater {
            id: cards

            model: root.controller.groups

            ConditionGroupCard {
                required property int index

                position: index
                dimmed: !root.controller.state.isEnabled
                locked: root.conditionsLocked
                // What keeps the page from being saved can go also while the conditions are off.
                removable: !root.controller.isSaving && (root.controller.state.isEnabled || hasProblem)
                onNetworkChosen: network => {
                    root.scrollArea.keepPlace();
                    root.controller.chooseNetwork(key, network);
                }
                onWifiNameEdited: text => root.controller.typeWifiName(key, text)
                onRangeEdited: text => root.controller.typeRange(key, text)
                onRemoveRequested: root.removeGroup(index, key)
            }
        }

        TextAction {
            id: addGroup

            iconName: "add"
            text: Tr.now.text("wireguard-tunnel-feature", "Add group")
            enabled: !root.conditionsLocked && root.controller.state.canAddGroup
            onClicked: root.controller.addGroup()
        }

        AddCurrent {
            text: root.controller.state.addWifiText
            enabled: !root.conditionsLocked && root.controller.state.canAddWifi
            onClicked: root.controller.addCurrentWifi()
        }

        AddCurrent {
            text: root.controller.state.addRangeText
            enabled: !root.conditionsLocked && root.controller.state.canAddRange
            onClicked: root.controller.addCurrentSubnet()
        }
    }

    Connections {
        target: root.controller

        function onGroupAdded(position: int) {
            (cards.itemAt(position) as ConditionGroupCard).focusNetwork();
        }
    }

    // The button goes away with its group. The focus moves to the group that takes its place, or the last one.
    function removeGroup(position: int, key: string) {
        controller.removeGroup(key);
        const next = cards.itemAt(Math.min(position, cards.count - 1)) as ConditionGroupCard;
        if (next && next.removable)
            next.focusRemove();
        else if (addGroup.enabled)
            addGroup.forceActiveFocus(Qt.TabFocusReason);
        else
            focusTitle();
    }

    // The name changes with the network, and must not change the height of the page.
    component AddCurrent: TextAction {
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        Layout.maximumWidth: implicitWidth
        singleLine: true
    }

    component LiveLine: LineText {
        Layout.fillWidth: true
        live: true
    }
}
