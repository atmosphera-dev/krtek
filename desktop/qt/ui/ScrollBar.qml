// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Templates as T

// A thin bar that gets wider under the mouse.
T.ScrollBar {
    id: root

    readonly property bool wide: hovered || pressed

    implicitWidth: 16
    padding: 2
    minimumSize: 0.05
    visible: size < 1
    Accessible.ignored: true

    contentItem: Item {
        Rectangle {
            anchors.right: parent.right
            width: root.wide ? 12 : 8
            height: parent.height
            radius: root.wide ? 6 : 4
            color: root.pressed || root.hovered ? Theme.chevron : Theme.controlOutline

            Behavior on width { NumberAnimation { duration: Theme.quick } }
        }
    }

    background: Rectangle {
        radius: 8
        color: root.wide ? Qt.rgba(0, 0, 0, 0.2) : "transparent"
    }
}
