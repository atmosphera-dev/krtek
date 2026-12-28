// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// Android's text button, such as "Add rule". The smaller `TextButton` is for notices.
BaseButton {
    id: root

    property string iconName: ""

    implicitWidth: implicitContentWidth + leftPadding + rightPadding
    implicitHeight: Math.max(36, implicitContentHeight)
    horizontalPadding: 12
    opacity: enabled ? 1 : Theme.dimmed

    contentItem: RowLayout {
        spacing: 8

        Icon {
            visible: root.iconName !== ""
            glyph: visible ? root.iconName : "add"
            color: Theme.hatYellow
        }

        UiText {
            Layout.fillWidth: true
            look: Theme.title
            text: root.text
            color: Theme.hatYellow
            wrapMode: Text.Wrap
            Accessible.ignored: true
        }
    }

    background: Rectangle {
        radius: 18
        color: root.hovered ? Theme.menuPanel : "transparent"

        FocusRing {
            visible: root.visualFocus
            gap: -2
            radius: parent.radius
        }
    }
}
