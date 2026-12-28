// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A code of letters and digits, such as that of a voucher: "ABCD-EFGH-IJKL-MNOP".
GroupedInput {
    id: root

    property bool invalid: problemText !== ""

    grouping: Grouping {
        letters: true
        separator: "-"
        maxLength: 16
        endsWithSeparator: true
    }
    placeholderText: "XXXX-XXXX-XXXX-XXXX"
    Layout.fillWidth: true
    implicitWidth: 240
    implicitHeight: 56
    leftPadding: 15
    rightPadding: 15
    look: Theme.title
    opacity: enabled ? 1 : Theme.dimmed

    background: FieldBox {
        radius: Theme.radius
        color: Theme.panel
        outline: Theme.controlOutline
        invalid: root.invalid
        focused: root.activeFocus
    }
}
