// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// "Routed ranges", in the review of an import and in their own editor.
Section {
    id: root

    required property FieldRows ranges
    // For information. They can't be routed.
    required property list<string> defaultRoutes

    title: Tr.now.text("wireguard-tunnel-feature", "Routed ranges")

    Group {
        visible: root.defaultRoutes.length > 0

        Repeater {
            model: root.defaultRoutes

            DefaultRoute {}
        }
    }

    RepeatedFields {
        rows: root.ranges
        label: Tr.now.text("wireguard-tunnel-feature", "Routed range")
        placeholder: "192.168.1.0/24"
        addText: Tr.now.text("wireguard-tunnel-feature", "Add range")

        function removeText(position: int): string {
            return Tr.now.text("wireguard-tunnel-feature", "Remove range %(position)d", { position: position });
        }
    }

    component DefaultRoute: Item {
        id: route

        required property string modelData

        Layout.fillWidth: true
        implicitHeight: Math.max(Theme.rowHeight, line.implicitHeight + frame.lineHeight + 12)

        RowFrame {
            id: frame

            anchors.fill: parent
            place: route.RowPlace
        }

        RowLayout {
            id: line

            anchors.fill: parent
            anchors.topMargin: frame.lineHeight
            anchors.leftMargin: 16
            anchors.rightMargin: 8
            spacing: 10
            opacity: 0.4

            Icon {
                glyph: "block"
                color: Theme.ink
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0

                UiText {
                    Layout.fillWidth: true
                    look: Theme.body
                    text: route.modelData
                }

                Note {
                    text: Tr.now.text("wireguard-tunnel-feature", "From the profile. Default routes can’t be selected.")
                }
            }
        }
    }
}
