// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Templates as T

// A small text over an item, once the pointer has rested on it.
T.ToolTip {
    id: root

    property bool shown: false

    visible: shown && text !== ""
    delay: 500
    closePolicy: T.Popup.CloseOnEscape | T.Popup.CloseOnPressOutsideParent
    margins: 8
    x: 0
    y: -height - 4
    width: Math.min(implicitContentWidth + leftPadding + rightPadding, 320)
    implicitHeight: contentHeight + topPadding + bottomPadding
    horizontalPadding: 10
    verticalPadding: 6

    contentItem: UiText {
        text: root.text
        wrapMode: Text.Wrap
        Accessible.ignored: true
    }

    background: Rectangle {
        radius: 8
        color: Theme.menuPanel
        border.color: Theme.menuEdge
    }
}
