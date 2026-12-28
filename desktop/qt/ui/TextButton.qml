// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// The action of a notice.
BaseButton {
    id: root

    implicitWidth: implicitContentWidth
    implicitHeight: implicitContentHeight
    padding: 0
    opacity: enabled ? 1 : Theme.dimmed

    contentItem: LineText {
        look: Theme.strongText
        text: root.text
        color: root.hovered ? Theme.ink : Theme.hatYellow
        Accessible.ignored: true
    }

    background: Item {
        FocusRing {
            visible: root.visualFocus
            innerRadius: 4
        }
    }
}
