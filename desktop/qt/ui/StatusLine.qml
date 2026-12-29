// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// How something goes, under what has started it. It has the height of a line also when it is empty, so that
// nothing below it moves.
RowLayout {
    id: root

    property string text: ""
    property bool busy: false
    property bool failed: false

    Layout.fillWidth: true
    spacing: 8
    Accessible.role: failed ? Accessible.AlertMessage : Accessible.StaticText
    Accessible.name: text

    Spinner {
        visible: root.busy
        size: 16
    }

    Note {
        Layout.leftMargin: root.busy ? 0 : 4
        Layout.minimumHeight: look.lineHeight
        text: root.text
        color: root.failed ? Theme.nosePink : Theme.value
        Accessible.ignored: true
    }
}
