// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// An icon to press. `text` says what it does, for screen readers.
BaseButton {
    id: root

    required property string iconName
    property real iconSize: 24
    property color color: Theme.ink
    property color hoverColor: Theme.hatYellow
    // Larger to click on than it looks.
    property real reach: 8

    implicitWidth: iconSize
    implicitHeight: iconSize
    padding: 0
    opacity: enabled ? 1 : Theme.dimmed

    contentItem: Icon {
        glyph: root.iconName
        size: root.iconSize
        color: area.containsMouse ? root.hoverColor : root.color
    }

    background: Item {
        FocusRing {
            visible: root.visualFocus
            innerRadius: parent.width / 2
        }
    }

    MouseArea {
        id: area

        anchors.fill: parent
        anchors.margins: -root.reach
        hoverEnabled: true
        onPressed: root.forceActiveFocus(Qt.MouseFocusReason)
        onClicked: root.click()
    }
}
