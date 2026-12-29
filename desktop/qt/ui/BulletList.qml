// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

// Sentences with a point in front of each.
ColumnLayout {
    id: root

    required property list<string> texts
    property TextStyle look: Theme.dialogText
    property color color: Theme.value

    Layout.fillWidth: true
    spacing: 0
    Accessible.role: Accessible.List

    Repeater {
        model: root.texts

        RowLayout {
            id: line

            required property string modelData

            spacing: 0

            // In the middle of the small letters of the first line, as Chromium computes it from the font.
            Item {
                Layout.preferredWidth: 20
                Layout.preferredHeight: root.look.lineHeight
                Layout.alignment: Qt.AlignTop

                Rectangle {
                    x: 3
                    y: Math.floor(3 * (root.look.above - Math.floor(root.look.above * 2 / 3)) / 2)
                    width: 5
                    height: 5
                    radius: 2.5
                    color: root.color
                }
            }

            UiText {
                Layout.fillWidth: true
                look: root.look
                color: root.color
                text: line.modelData
                wrapMode: Text.Wrap
                Accessible.role: Accessible.ListItem
                Accessible.name: text
            }
        }
    }
}
