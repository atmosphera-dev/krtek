// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A text to type in a form. What is wrong with it is said at the end of the page.
FormRow {
    id: root

    property string value: ""
    property string placeholder: ""
    // For screen readers.
    property string problemText: ""

    signal edited(value: string)

    invalid: problemText !== ""
    focused: field.activeFocus
    onPressed: field.forceActiveFocus(Qt.MouseFocusReason)

    FieldInput {
        id: field

        Layout.fillWidth: true
        implicitHeight: 40
        // A browser keeps this much free around the text of a field.
        spaceAbove: 2
        rightPadding: 2
        label: root.title
        value: root.value
        placeholderText: root.placeholder
        problemText: root.problemText
        horizontalAlignment: TextInput.AlignRight
        onEdited: value => root.edited(value)
    }
}
