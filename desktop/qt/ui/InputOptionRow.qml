// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// An option with a value to type, such as a port. Enter chooses it with a valid value. When the user goes
// elsewhere, a wrong value goes back to the last valid one.
FocusScope {
    id: root

    required property string text
    property bool selected: false
    // The value that is saved.
    property string value: ""
    property string placeholder: ""
    property string hint: ""
    property int maximumLength: 5
    property alias validator: field.validator
    readonly property bool valid: field.acceptableInput && root.isValid(draft)
    property string draft: value
    property string lastValid: value

    signal chosen(value: string)

    // Whether a text can be saved. The page declares this function again with its own rule.
    function isValid(text: string): bool {
        return text !== "";
    }

    // What is left of a text that was typed, for example only its digits.
    function cleaned(text: string): string {
        return text;
    }

    function focusInput() {
        field.forceActiveFocus(Qt.TabFocusReason);
    }

    function choose() {
        if (valid)
            chosen(draft);
    }

    // Enter ends the typing. The row keeps the focus, so that the keys go on from here.
    function submit() {
        if (!valid)
            return;
        choose();
        field.focus = false;
    }

    // With the mouse or by a screen reader.
    function press() {
        focusInput();
        if (!selected)
            choose();
    }

    Layout.fillWidth: true
    implicitWidth: line.implicitWidth + 50
    implicitHeight: Theme.rowHeight
    RovingStop.selected: selected
    Accessible.role: Accessible.ListItem
    Accessible.name: text
    Accessible.selectable: true
    Accessible.selected: selected
    Accessible.onPressAction: press()
    onValueChanged: {
        draft = value;
        lastValid = value;
    }
    onActiveFocusChanged: {
        if (activeFocus)
            return;
        // For the next time that the keyboard comes here.
        field.focus = true;
        if (valid)
            lastValid = draft;
        else
            draft = lastValid;
    }

    RowFrame {
        anchors.fill: parent
        place: root.RowPlace
        level: 1
        hovered: hover.hovered
        pressed: tap.pressed
    }

    HoverHandler {
        id: hover
    }

    TapHandler {
        id: tap

        onTapped: root.press()
    }

    RowLayout {
        id: line

        anchors.fill: parent
        anchors.leftMargin: 33
        anchors.rightMargin: 9
        spacing: 8

        OptionLabel {
            Layout.fillWidth: true
            text: root.text
            selected: root.selected
            opacity: root.enabled ? 1 : 0.4
        }

        SmallField {
            id: field

            Layout.fillWidth: false
            implicitWidth: 102
            focus: true
            focusPolicy: Qt.ClickFocus
            label: root.text
            hint: root.hint
            value: root.draft
            placeholderText: root.placeholder
            maximumLength: root.maximumLength
            invalid: !root.valid && root.draft !== root.value
            onEdited: text => root.draft = root.cleaned(text)
            onAccepted: root.submit()
        }
    }
}
