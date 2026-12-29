// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// The box of a checkbox.
Rectangle {
    id: root

    required property bool on

    implicitWidth: 18
    implicitHeight: 18
    radius: 2
    color: on ? Theme.ink : "transparent"
    border.width: 2
    border.color: Theme.ink

    Icon {
        anchors.centerIn: parent
        visible: root.on
        glyph: "icon-checkbox-checkmark"
        size: 12
        color: Theme.background
    }
}
