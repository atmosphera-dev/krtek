// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// "How it works", which opens in place.
Group {
    id: root

    property bool expanded: false

    BaseRow {
        id: header

        text: Tr.now.text("local-network-rules-feature", "How it works")
        holdsState: true
        checked: root.expanded
        Accessible.role: Accessible.Button
        onClicked: root.expanded = !root.expanded

        contentItem: RowLayout {
            spacing: 10

            Icon {
                glyph: "info"
                color: Theme.hatYellow
            }

            LineText {
                Layout.fillWidth: true
                look: Theme.title
                text: header.text
                Accessible.ignored: true
            }

            Icon {
                glyph: root.expanded ? "keyboard-arrow-up" : "keyboard-arrow-down"
                color: Theme.ink
            }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        Layout.topMargin: 11
        Layout.bottomMargin: 10
        Layout.leftMargin: 16
        Layout.rightMargin: 16
        visible: root.expanded
        spacing: 0

        Note {
            text: Tr.now.text("local-network-rules-feature", "The connected bypass allows local multicast and broadcast traffic, and traffic to and from private IP ranges, to bypass the Mullvad tunnel.")
        }

        InkNote {
            Layout.topMargin: 12
            look: Theme.strongText
            text: Tr.now.text("local-network-rules-feature", "Private IP ranges")
        }

        Repeater {
            model: ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "169.254.0.0/16", "fe80::/10", "fc00::/7"]

            Note {
                required property string modelData

                text: modelData
            }
        }
    }
}
