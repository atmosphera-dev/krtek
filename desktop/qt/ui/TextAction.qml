// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// Android's text button, such as "Add rule". The smaller `TextButton` is for notices.
BaseButton {
    id: root

    property string iconName: ""
    // For a text from outside, which is cut instead of making the button higher.
    property bool singleLine: false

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

        LineText {
            Layout.fillWidth: true
            look: Theme.title
            text: root.text
            color: Theme.hatYellow
            wrapMode: root.singleLine ? Text.NoWrap : Text.Wrap
            maximumLineCount: root.singleLine ? 1 : 100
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
