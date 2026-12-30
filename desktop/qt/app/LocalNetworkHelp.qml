// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// "How it works", which opens in place.
Group {
    id: root

    property bool expanded: false
    readonly property TextStyle rangeText: TextStyle {
        size: Theme.text.size
        lineHeight: Theme.text.lineHeight
        equalDigits: true
    }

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
        Layout.topMargin: 9
        Layout.bottomMargin: 40
        Layout.leftMargin: 16
        Layout.rightMargin: 16
        visible: root.expanded
        spacing: Theme.sectionGap

        InkNote {
            text: Tr.now.text("local-network-rules-feature", "The connected bypass allows local multicast and broadcast traffic, and traffic to and from private IP ranges, to bypass the Mullvad tunnel.")
        }

        Note {
            color: Theme.hatYellow
            look: Theme.strongText
            text: Tr.now.text("local-network-rules-feature", "Private IP ranges")
        }

        GridLayout {
            Layout.fillWidth: true
            columns: 2
            uniformCellWidths: true
            columnSpacing: 16
            rowSpacing: 5

            Repeater {
                model: ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "169.254.0.0/16", "fe80::/10", "fc00::/7"]

                ColumnLayout {
                    id: cell

                    required property string modelData

                    Layout.fillWidth: true
                    spacing: 5

                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 1
                        color: Theme.menuEdge
                    }

                    InkNote {
                        look: root.rangeText
                        text: cell.modelData
                    }
                }
            }
        }
    }
}
