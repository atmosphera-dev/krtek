// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

// Two or more views of the same page, of which one is shown.
Item {
    id: root

    required property list<string> texts
    required property int current

    signal chosen(index: int)

    Layout.fillWidth: true
    implicitWidth: 200
    implicitHeight: 44

    Rectangle {
        anchors.fill: parent
        radius: height / 2
        color: Theme.panel
        border.color: Theme.edge
    }

    RowLayout {
        anchors.fill: parent
        anchors.margins: 1
        spacing: 0

        Repeater {
            id: parts

            model: root.texts

            BaseButton {
                id: part

                required property int index
                required property string modelData
                readonly property bool selected: index === root.current
                readonly property real leftCorner: index === 0 ? height / 2 : 0
                readonly property real rightCorner: index === parts.count - 1 ? height / 2 : 0

                Layout.fillWidth: true
                Layout.fillHeight: true
                // All of them are equally wide.
                Layout.preferredWidth: 1
                text: modelData
                holdsState: true
                checked: selected
                onClicked: root.chosen(index)

                contentItem: Item {
                    LineText {
                        anchors.verticalCenter: parent.verticalCenter
                        width: parent.width
                        look: Theme.strongText
                        text: part.text
                        color: part.selected ? Theme.background : Theme.ink
                        horizontalAlignment: Text.AlignHCenter
                        Accessible.ignored: true
                    }
                }

                background: Rectangle {
                    topLeftRadius: part.leftCorner
                    bottomLeftRadius: part.leftCorner
                    topRightRadius: part.rightCorner
                    bottomRightRadius: part.rightCorner
                    color: part.selected ? Theme.hatYellow : part.hovered ? Theme.menuPanel : "transparent"

                    FocusRing {
                        visible: part.visualFocus
                        gap: -4
                        radius: height / 2
                        border.color: part.selected ? Theme.background : Theme.ink
                    }
                }
            }
        }
    }
}
