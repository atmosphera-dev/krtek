// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Templates as T

// What all buttons and rows have in common. `text` is the name for screen readers.
T.AbstractButton {
    id: root

    property string description: ""

    hoverEnabled: true
    focusPolicy: Qt.StrongFocus
    Accessible.name: text
    Accessible.description: description

    // Qt itself only listens to Space on Linux.
    function pressEnter(event: KeyEvent) {
        event.accepted = true;
        if (!event.isAutoRepeat)
            click();
    }

    Keys.onReturnPressed: event => pressEnter(event)
    Keys.onEnterPressed: event => pressEnter(event)
}
