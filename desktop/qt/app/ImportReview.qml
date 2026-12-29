// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

// What will be saved. The keys are with the service by now, and nothing here has ever seen them.
WireGuardStep {
    id: root

    required property WireGuardController controller

    function save() {
        controller.save();
    }

    saveText: Tr.now.text("", "Save")

    Section {
        Group {
            ValueRow {
                title: Tr.now.text("wireguard-tunnel-feature", "Protocol")
                value: root.controller.review.protocol
            }

            ValueRow {
                title: Tr.now.text("wireguard-tunnel-feature", "Peer endpoint")
                value: root.controller.review.endpoint
            }

            ValueRow {
                title: Tr.now.text("wireguard-tunnel-feature", "Tunnel addresses")
                value: root.controller.review.addresses
            }
        }

        InsetNote {
            text: Tr.now.text("wireguard-tunnel-feature", "Keys are hidden.")
        }
    }

    Group {
        ValueRow {
            title: Tr.now.text("wireguard-tunnel-feature", "Imported DNS")
            value: root.controller.review.dns
        }
    }

    RangeFields {
        enabled: !root.controller.isSaving
        ranges: root.controller.ranges
        defaultRoutes: root.controller.review.defaultRoutes
    }

    Group {
        SwitchRow {
            title: Tr.now.text("wireguard-tunnel-feature", "Use for Split DNS")
            wraps: true
            on: root.controller.review.usesSplitDns
            enabled: root.controller.review.canUseSplitDns
            onChangeRequested: on => root.controller.setUsesSplitDns(on)
        }
    }

    Note {
        visible: root.controller.review.usesSplitDns && root.controller.review.replacesSplitDns
        text: Tr.now.text("wireguard-tunnel-feature", "Saving will update your Split DNS settings.")
    }

    SplitDnsFields {
        visible: root.controller.review.usesSplitDns
        enabled: !root.controller.isSaving
        form: root.controller.splitDns
        turnsOn: true
    }

    Section {
        visible: root.controller.review.ignored !== ""

        Group {
            ValueRow {
                title: Tr.now.text("wireguard-tunnel-feature", "Unsupported settings")
                value: root.controller.review.ignored
            }
        }

        InsetNote {
            text: Tr.now.text("wireguard-tunnel-feature", "These settings are ignored.")
        }
    }

    Note {
        text: Tr.now.text("wireguard-tunnel-feature", "WireGuard stays off until you turn it on.")
    }
}
