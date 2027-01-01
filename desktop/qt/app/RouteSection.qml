// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// Which way it went out of this computer, or why it went nowhere.
Section {
    id: root

    // Rows of {iconName, isBlocked, title, family, details, server, isServerKnown}
    required property var routes
    // While there is no route.
    required property string note

    title: Tr.now.text("tools-feature", "Route out of device")

    Group {
        ToolRow {
            first: true
            visible: rows.count === 0
            title: root.note
        }

        Repeater {
            id: rows

            model: root.routes

            ColumnLayout {
                id: route

                required property int index
                required property string iconName
                required property bool isBlocked
                required property string title
                required property string family
                required property var details
                required property string server
                required property bool isServerKnown

                Layout.fillWidth: true
                spacing: 0

                ToolRow {
                    first: route.index === 0
                    iconName: route.iconName
                    iconColor: route.isBlocked ? Theme.nosePink : Theme.hatYellow
                    title: route.title

                    Note {
                        visible: text !== ""
                        text: route.family
                    }

                    Repeater {
                        model: route.details

                        Note {
                            required property var modelData

                            text: modelData.text
                            color: modelData.isError ? Theme.nosePink : Theme.value
                        }
                    }
                }

                ToolRow {
                    visible: route.server !== ""
                    title: Tr.now.text("tools-feature", "DNS server used")

                    // An address is there to be copied.
                    SelectableText {
                        Layout.fillWidth: true
                        text: route.server
                        color: route.isServerKnown ? Theme.ink : Theme.value
                    }
                }
            }
        }
    }
}
