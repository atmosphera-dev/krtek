// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A filter that is in use. One with a cross goes away when it is pressed.
BaseButton {
    id: root

    property bool removable: false
    // For screen readers.
    property string name: text

    implicitWidth: implicitContentWidth + leftPadding + rightPadding
    implicitHeight: Math.max(24, implicitContentHeight + topPadding + bottomPadding)
    horizontalPadding: 8
    verticalPadding: 4
    hoverEnabled: removable
    focusPolicy: removable ? Qt.StrongFocus : Qt.NoFocus
    Accessible.name: name
    Accessible.role: removable ? Accessible.Button : Accessible.StaticText

    contentItem: RowLayout {
        spacing: 4

        LineText {
            Layout.fillWidth: true
            look: Theme.strongSmall
            text: root.text
            opacity: root.enabled ? 1 : 0.4
            Accessible.ignored: true
        }

        Icon {
            visible: root.removable
            glyph: "icon-cross"
            size: 18
            color: root.down || root.hovered ? Theme.ink : Theme.value
        }
    }

    background: Rectangle {
        radius: 8
        color: root.removable && root.down ? Theme.menuPanel : root.removable && root.hovered ? Theme.chipHover : Theme.edge

        FocusRing {
            visible: root.visualFocus
            gap: 0
            innerRadius: parent.radius
        }
    }
}
