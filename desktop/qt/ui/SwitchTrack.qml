// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// Android's switch, with a thumb that grows when it is on.
Rectangle {
    id: root

    required property bool checked

    implicitWidth: 52
    implicitHeight: 32
    radius: 16
    color: checked ? Theme.hatYellow : Theme.background
    opacity: checked && !enabled ? Theme.dimmed : 1
    // As one picture. Otherwise the track shines through the thumb.
    layer.enabled: opacity < 1
    border.width: 2
    border.color: checked ? Theme.hatYellow : enabled ? Theme.controlOutline : Theme.edge

    Behavior on color { ColorAnimation { duration: Theme.quick; easing.type: Easing.OutQuad } }
    Behavior on border.color { ColorAnimation { duration: Theme.quick; easing.type: Easing.OutQuad } }

    // Half of the track, on the side that shows the state. The thumb is in its middle.
    Item {
        id: side

        width: root.height
        height: root.height
        x: root.checked ? root.width - width : 0

        Behavior on x { NumberAnimation { duration: Theme.quick; easing.type: Easing.OutQuad } }

        Rectangle {
            anchors.centerIn: parent
            width: root.checked ? 24 : 16
            height: width
            radius: width / 2
            color: root.checked ? Theme.background : Theme.value
            opacity: !root.checked && !root.enabled ? 0.2 : 1

            Behavior on width { NumberAnimation { duration: Theme.quick; easing.type: Easing.OutQuad } }
        }
    }
}
