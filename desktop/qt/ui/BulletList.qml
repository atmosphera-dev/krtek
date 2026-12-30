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
    property color pointColor: color
    // Separate entries inside a Group.
    property bool divided: false
    readonly property int inset: divided ? (Theme.compact ? 10 : Theme.groupGap) : 0
    // The space in front of a sentence, with its point.
    property int indent: 20
    // Where the point is in that space: in the middle of the small letters of the first line, as Chromium
    // computes it from the font.
    property point pointPlace: Qt.point(3, Math.floor(3 * (look.above - Math.floor(look.above * 2 / 3)) / 2))

    Layout.fillWidth: true
    spacing: 0
    Accessible.role: Accessible.List

    Repeater {
        model: root.texts

        ColumnLayout {
            id: line

            required property int index
            required property string modelData

            Layout.fillWidth: true
            spacing: 0

            Rectangle {
                visible: root.divided && line.index > 0
                Layout.fillWidth: true
                implicitHeight: 1
                color: Theme.edge
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.margins: root.inset
                spacing: 0

                Item {
                    Layout.preferredWidth: root.indent
                    Layout.preferredHeight: root.look.lineHeight
                    Layout.alignment: Qt.AlignTop

                    Rectangle {
                        x: root.pointPlace.x
                        y: root.pointPlace.y
                        width: 5
                        height: 5
                        radius: 2.5
                        color: root.pointColor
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
}
