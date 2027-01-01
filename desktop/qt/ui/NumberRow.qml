// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A setting with a number to type. Enter and leaving the field save it, and a wrong one goes back.
StackHeader {
    id: root

    // What is saved.
    required property string value
    property string placeholder: ""
    property string hint: ""
    property int maximumLength: 4
    property string draft: value
    property string sent: value

    signal chosen(value: string)

    // The page declares both functions again with its own rules.
    function isValid(text: string): bool {
        return true;
    }

    function cleaned(text: string): string {
        return text;
    }

    function choose() {
        if (!isValid(draft) || draft === sent)
            return;
        sent = draft;
        chosen(draft);
    }

    // Tab goes on from here after the typing, and doesn't stop at the field again.
    activeFocusOnTab: activeFocus

    // Enter ends the typing.
    function submit() {
        if (!isValid(draft))
            return;
        choose();
        forceActiveFocus(Qt.OtherFocusReason);
    }

    // The last one was not saved, so the same one can be chosen again.
    function onNotSaved() {
        sent = value;
    }

    // For the setting that the user has been taken to.
    function takeFocus() {
        field.forceActiveFocus(Qt.OtherFocusReason);
    }

    onValueChanged: {
        draft = value;
        sent = value;
    }

    SmallField {
        id: field

        Layout.fillWidth: false
        implicitWidth: 102
        activeFocusOnTab: !root.activeFocus
        label: root.title
        hint: root.hint
        placeholderText: root.placeholder
        maximumLength: root.maximumLength
        value: root.draft
        invalid: !root.isValid(root.draft)
        onEdited: text => root.draft = root.cleaned(text)
        onAccepted: root.submit()
        onActiveFocusChanged: {
            if (activeFocus)
                return;
            if (root.isValid(root.draft))
                root.choose();
            else
                root.draft = root.value;
        }
    }
}
