// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// The same rows in every state. Only their texts change.
WireGuardStep {
    id: root

    required property WireGuardController controller

    Group {
        SwitchRow {
            title: Tr.now.text("wireguard-tunnel-feature", "Use WireGuard tunnel")
            subtitle: root.controller.tunnel.status
            subtitleColor: root.controller.tunnel.isUnprotected ? Theme.nosePink
                : root.controller.tunnel.isPaused ? Theme.grassGreen
                : Theme.value
            on: root.controller.tunnel.isOn
            enabled: root.controller.tunnel.canSwitch
            onChangeRequested: on => root.controller.switchTunnel(on)
        }
    }

    Group {
        SwitchRow {
            title: Tr.now.text("wireguard-tunnel-feature", "Route through Mullvad")
            subtitle: Tr.now.text("wireguard-tunnel-feature", "Send WireGuard traffic inside Mullvad. Pauses while Mullvad is off.")
            wraps: true
            on: root.controller.tunnel.throughMullvad
            enabled: root.controller.tunnel.canChange
            onChangeRequested: on => root.controller.setThroughMullvad(on)
        }
    }

    Group {
        ActionRow {
            title: Tr.now.text("wireguard-tunnel-feature", "Auto-switch conditions")
            value: root.controller.tunnel.conditions
            valueColor: root.controller.tunnel.isPausedByConditions ? Theme.grassGreen : Theme.value
            opensPage: true
            enabled: root.controller.tunnel.canChange
            onClicked: root.controller.openConditions()
        }
    }

    Section {
        Group {
            ValueRow {
                title: Tr.now.text("wireguard-tunnel-feature", "Protocol")
                value: root.controller.tunnel.protocol
            }

            ValueRow {
                title: Tr.now.text("wireguard-tunnel-feature", "Routed ranges")
                value: root.controller.tunnel.routedRanges
            }

            ActionRow {
                iconName: "storage"
                title: Tr.now.text("wireguard-tunnel-feature", "Split DNS")
                value: root.controller.tunnel.splitDns
                opensPage: true
                onClicked: root.controller.openSplitDns()
            }
        }

        InsetNote {
            // Two lines, so that the buttons below stay in place when the ranges are not protected.
            Layout.minimumHeight: 2 * look.lineHeight
            text: root.controller.tunnel.scope
            color: root.controller.tunnel.scopeIsProblem ? Theme.nosePink : Theme.value
        }

        InsetNote {
            visible: text !== ""
            text: root.controller.tunnel.blockedRanges
            // It keeps its place, so that the buttons below don't move when the network changes.
            opacity: root.controller.tunnel.rangesDirect ? 0 : 1
            Accessible.ignored: root.controller.tunnel.rangesDirect
        }
    }

    Section {
        RowLayout {
            spacing: 16

            TextAction {
                iconName: "edit"
                text: Tr.now.text("wireguard-tunnel-feature", "Edit")
                enabled: root.controller.tunnel.canChange
                onClicked: root.controller.openRanges()
            }

            TextAction {
                iconName: "delete"
                text: Tr.now.text("wireguard-tunnel-feature", "Delete")
                enabled: root.controller.tunnel.canDelete
                onClicked: root.controller.askToDelete()
            }
        }

        // The last thing on the page, so that it moves nothing.
        LiveNote {
            text: root.controller.tunnel.note
        }
    }
}
