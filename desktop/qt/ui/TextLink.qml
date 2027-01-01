// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// A link behind a text of the same size.
BaseButton {
    id: root

    implicitWidth: implicitContentWidth
    implicitHeight: implicitContentHeight
    padding: 0

    contentItem: LineText {
        id: label

        look: Theme.strongText
        text: root.text
        color: root.hovered ? Theme.value : Theme.ink
        Accessible.ignored: true

        // The one of Qt is too close to the letters.
        Rectangle {
            anchors.top: parent.baseline
            anchors.topMargin: 2
            width: label.contentWidth
            height: 1
            color: label.color
        }
    }

    background: Item {
        FocusRing {
            visible: root.visualFocus
            innerRadius: 4
        }
    }
}
