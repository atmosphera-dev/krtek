// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// A link next to a value, such as "Manage devices".
BaseButton {
    id: root

    implicitWidth: implicitContentWidth + leftPadding + rightPadding
    implicitHeight: implicitContentHeight + topPadding + bottomPadding
    horizontalPadding: 8
    verticalPadding: 7

    contentItem: LineText {
        id: label

        look: Theme.title
        text: root.text
        color: root.hovered ? Theme.ink : Theme.hatYellow
        Accessible.ignored: true

        // The one of Qt is too close to the letters.
        Rectangle {
            anchors.top: parent.baseline
            anchors.topMargin: 3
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
