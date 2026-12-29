// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// An entry of a `Menu`.
BaseButton {
    id: root

    property string iconName: ""

    // It was chosen, and the menu has closed.
    signal triggered

    Layout.fillWidth: true
    implicitWidth: implicitContentWidth + leftPadding + rightPadding
    implicitHeight: implicitContentHeight + topPadding + bottomPadding
    horizontalPadding: 16
    verticalPadding: 9
    Accessible.role: Accessible.MenuItem
    RovingStop.selected: false

    contentItem: RowLayout {
        spacing: 10
        opacity: root.enabled ? 1 : 0.2

        Icon {
            visible: root.iconName !== ""
            glyph: visible ? root.iconName : "add"
            size: 18
            color: Theme.ink
        }

        UiText {
            Layout.fillWidth: true
            text: root.text
            wrapMode: Text.Wrap
            Accessible.ignored: true
        }
    }

    background: Rectangle {
        color: root.down ? Theme.optionHover : root.hovered ? Theme.edge : "transparent"

        FocusRing {
            visible: root.visualFocus
            gap: -2
        }
    }
}
