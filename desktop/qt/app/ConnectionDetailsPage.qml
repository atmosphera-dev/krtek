// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

// The rows stay when a value isn't known, for example while connecting.
PageFrame {
    id: root

    required property ConnectionDetailsController controller

    title: Tr.now.text("connect-view", "Connection details")

    Group {
        ValueRow {
            title: Tr.now.text("connection-info", "In")
            value: root.controller.state.in
        }

        ValueRow {
            title: Tr.now.text("connection-info", "Out %(ipVersion)s", { ipVersion: "IPv4" })
            value: root.controller.state.outIpv4
        }

        ValueRow {
            title: Tr.now.text("connection-info", "Out %(ipVersion)s", { ipVersion: "IPv6" })
            value: root.controller.state.outIpv6
        }
    }
}
