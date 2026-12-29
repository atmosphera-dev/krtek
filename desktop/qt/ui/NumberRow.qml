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

    // The last one was not saved, so the same one can be chosen again.
    function onNotSaved() {
        sent = value;
    }

    // Shows where the user has been taken to.
    function reveal() {
        field.forceActiveFocus(Qt.OtherFocusReason);
        flash();
    }

    onValueChanged: {
        draft = value;
        sent = value;
    }

    SmallField {
        id: field

        Layout.fillWidth: false
        implicitWidth: 102
        label: root.title
        hint: root.hint
        placeholderText: root.placeholder
        maximumLength: root.maximumLength
        value: root.draft
        invalid: !root.isValid(root.draft)
        onEdited: text => root.draft = root.cleaned(text)
        onAccepted: root.choose()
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
