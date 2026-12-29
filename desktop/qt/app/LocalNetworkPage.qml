// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// Mullvad's own sharing of the local network, and the rules, which are separate from it.
PageFrame {
    id: root

    required property LocalNetworkController controller

    title: Tr.now.text("vpn-settings-view", "Local network sharing")

    Section {
        PlainHeading {
            text: Tr.now.text("local-network-rules-feature", "Sharing while connected")
        }

        Note {
            text: Tr.now.text("local-network-rules-feature", "Use local file sharing, printing, media streaming and device discovery while connected to Mullvad.")
        }

        MarkedText {
            Layout.fillWidth: true
            color: Theme.value
            text: Tr.now.emphasized(Tr.now.styled("local-network-rules-feature", "<b>It can reduce your anonymity</b> by making your device visible to others. Avoid it on public or untrusted networks."))
        }
    }

    LocalNetworkHelp {}

    Group {
        SwitchRow {
            title: Tr.now.text("local-network-rules-feature", "Bypass while connected")
            wraps: true
            on: root.controller.allowsLan
            onChangeRequested: on => root.controller.setAllowsLan(on)
        }
    }

    Rectangle {
        Layout.fillWidth: true
        implicitHeight: 1
        color: Theme.edge
    }

    Section {
        PlainHeading {
            text: Tr.now.text("local-network-rules-feature", "Local network rules")
        }

        InkNote {
            text: Tr.now.text("local-network-rules-feature", "Save local addresses, optionally for a specific Wi-Fi.")
        }

        Group {
            SwitchRow {
                title: Tr.now.text("local-network-rules-feature", "Local network rules")
                wraps: true
                on: root.controller.state.isOn
                enabled: root.controller.state.canChange
                onChangeRequested: on => root.controller.switchRules(on)
            }
        }

        Group {
            SwitchRow {
                title: Tr.now.text("local-network-rules-feature", "Excluded apps skip local rules")
                wraps: true
                on: root.controller.state.excludedAppsSkip
                enabled: root.controller.state.canChange
                onChangeRequested: on => root.controller.setExcludedAppsSkip(on)
            }
        }

        InkNote {
            text: Tr.now.text("local-network-rules-feature", "On: Excluded apps skip local rules and the WireGuard tunnel. Off: They can use both while Mullvad is disconnected. Changing this setting or the Mullvad connection can close open connections.")
        }

        // Four lines, which is what the longest of these texts takes in the smallest window. The rules
        // below stay in place when it changes.
        LiveNote {
            Layout.minimumHeight: 4 * look.lineHeight
            text: root.controller.state.status
            color: root.controller.state.statusIsProblem ? Theme.nosePink : Theme.ink
        }

        // Two lines, for the same reason. Not there at all with a service that never has something to say.
        LiveNote {
            Layout.minimumHeight: 2 * look.lineHeight
            visible: root.controller.state.hasGuard
            text: root.controller.state.guard
            color: Theme.ink
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: rules.count > 0
        spacing: 0
        Accessible.role: Accessible.List

        Repeater {
            id: rules

            model: root.controller.rules

            LocalRule {
                canChange: root.controller.state.canChange
                onEditRequested: root.controller.editRule(key)
                onDeleteRequested: root.controller.askToDelete(key)
            }
        }
    }

    InkNote {
        visible: root.controller.state.isEmpty
        text: Tr.now.text("local-network-rules-feature", "Add a rule to choose local addresses.")
    }

    ActionButton {
        id: add

        kind: ActionButton.Secondary
        text: Tr.now.text("local-network-rules-feature", "Add rule")
        enabled: root.controller.state.canChange
        onClicked: root.controller.addRule()
    }

    ConfirmDialog {
        shown: root.controller.asksToEnable
        title: Tr.now.text("local-network-rules-feature", "Enable local network rules?")
        text: root.controller.state.enableText
        cancelText: Tr.now.text("", "Cancel")
        confirmText: Tr.now.text("", "Enable")
        onCancelRequested: root.controller.cancelEnabling()
        onConfirmed: root.controller.enableRules()
    }

    ConfirmDialog {
        id: deletion

        shown: root.controller.asksToDelete
        title: Tr.now.text("local-network-rules-feature", "Delete rule?")
        text: root.controller.deletionText
        errorText: root.controller.deletionError
        cancelText: Tr.now.text("", "Cancel")
        confirmText: Tr.now.text("local-network-rules-feature", "Delete")
        destructive: true
        onCancelRequested: root.controller.cancelDeletion()
        onConfirmed: root.controller.confirmDeletion()
    }

    Connections {
        target: root.controller

        // The button that had the focus is gone with its rule.
        function onRuleDeleted() {
            deletion.focusReturn.giveTo(add);
        }
    }
}
