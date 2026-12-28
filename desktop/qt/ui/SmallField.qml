// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A field in a row, such as a port next to its name.
FieldInput {
    id: root

    property bool invalid: problemText !== ""

    Layout.fillWidth: true
    implicitWidth: 206
    implicitHeight: 40
    leftPadding: 12
    rightPadding: 12
    opacity: enabled ? 1 : Theme.dimmed

    background: FieldBox {
        radius: 12
        color: Theme.background
        outline: Theme.controlOutline
        invalid: root.invalid
        focused: root.activeFocus
        hovered: root.hovered
    }
}
