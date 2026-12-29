// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A field for names. While it is empty, the label is where the value goes.
FocusScope {
    id: root

    required property string label
    property string value: ""
    // Hides what is typed.
    property bool secret: false
    property bool readOnly: false
    // Takes the place of the label while the value is wrong, so that nothing moves.
    property string problemText: ""
    property alias maximumLength: input.maximumLength
    // For a form that keeps its own text, see `FormText`.
    property string fieldName: ""
    property alias keepsText: input.keepsText
    property alias typed: input.text

    readonly property bool invalid: problemText !== ""
    readonly property bool labelAbove: input.length > 0 || input.activeFocus || input.preeditText !== ""

    signal edited(value: string)
    signal accepted

    function focusInput() {
        input.forceActiveFocus(Qt.TabFocusReason);
    }

    function forget() {
        input.forget();
    }

    Layout.fillWidth: true
    implicitWidth: 120
    implicitHeight: 56
    opacity: enabled ? 1 : Theme.dimmed

    Rectangle {
        anchors.fill: parent
        topLeftRadius: 4
        topRightRadius: 4
        color: Theme.panel
    }

    Rectangle {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: input.activeFocus ? 2 : 1
        color: root.invalid ? Theme.nosePink : input.activeFocus ? Theme.hatYellow : Theme.value
    }

    FieldInput {
        id: input

        anchors.fill: parent
        focus: true
        leftPadding: 16
        rightPadding: 16
        topPadding: 20
        bottomPadding: 5
        label: root.invalid ? root.problemText : root.label
        value: root.value
        secret: root.secret
        readOnly: root.readOnly
        onEdited: value => root.edited(value)
        onAccepted: root.accepted()
    }

    LineText {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.leftMargin: 16
        anchors.rightMargin: 16
        anchors.top: root.labelAbove ? parent.top : undefined
        anchors.topMargin: 7
        anchors.verticalCenter: root.labelAbove ? undefined : parent.verticalCenter
        look: root.labelAbove ? Theme.small : Theme.body
        text: input.label
        color: root.invalid ? Theme.nosePink : Theme.ink
        Accessible.ignored: true
    }
}
