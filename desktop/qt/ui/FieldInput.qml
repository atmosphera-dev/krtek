// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Templates as T

// The text of a field, without a box. It shows `value`, and asks for another one while the user types.
T.TextField {
    id: root

    required property string label
    property string value: ""
    property TextStyle look: Theme.body
    property string problemText: ""
    property string hint: ""
    property bool secret: false
    // The text is only in the field, and nobody gives it a value. For keys, which no other property may hold.
    property bool keepsText: false
    // A field drops line breaks. With this, text of several lines is given to `linesPasted` instead.
    property bool splitsLines: false

    // Text that is cut is shown with "..." while nobody types in it.
    readonly property bool shortened: !activeFocus && !secret && contentWidth > textWidth

    readonly property real textWidth: width - leftPadding - rightPadding
    readonly property real textHeight: height - topPadding - bottomPadding

    signal edited(value: string)
    signal linesPasted(text: string, start: int, end: int)

    function showValue() {
        if (keepsText || text === value)
            return;
        const caret = cursorPosition;
        text = value;
        cursorPosition = Math.min(caret, length);
    }

    // Empty, also for undo. Only another text makes Qt drop what undo knows, so an empty one needs two steps.
    function forget() {
        text = " ";
        text = "";
    }

    // What the user has typed is in `text` by now.
    function takeTyped() {
        edited(text);
        showValue();
    }

    function pasteText() {
        if (readOnly)
            return;
        const lines = splitsLines ? pasted.severalLines() : "";
        if (lines !== "")
            linesPasted(lines, selectionStart, selectionEnd);
        else
            paste();
    }

    implicitWidth: 100
    padding: 0
    font: look.font
    color: shortened ? "transparent" : Theme.ink
    selectionColor: Theme.hatYellow
    selectedTextColor: Theme.background
    verticalAlignment: TextInput.AlignVCenter
    echoMode: secret ? TextInput.Password : TextInput.Normal
    passwordCharacter: "\u2022"
    inputMethodHints: Qt.ImhNoAutoUppercase | Qt.ImhNoPredictiveText | (secret ? Qt.ImhSensitiveData : Qt.ImhNone)
    selectByMouse: true
    persistentSelection: menu.opened
    hoverEnabled: true
    clip: true
    // Qt doesn't tell the name of a password field.
    Accessible.name: label
    Accessible.description: [secret ? label : "", problemText !== "" ? problemText : hint].join(" ").trim()

    onValueChanged: showValue()
    onTextEdited: takeTyped()
    Component.onCompleted: {
        showValue();
        cursorPosition = length;
    }

    Keys.onPressed: event => {
        if (splitsLines && event.matches(StandardKey.Paste)) {
            pasteText();
            event.accepted = true;
        }
    }

    cursorDelegate: TextCaret {
        shown: root.cursorVisible
        position: root.cursorPosition
    }

    placeholderTextColor: Theme.value

    // Where the text is, for what is shown instead of it.
    Item {
        x: root.leftPadding
        y: root.topPadding
        width: root.textWidth
        height: root.textHeight

        LineText {
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width
            visible: root.length === 0 && root.preeditText === ""
            look: root.look
            text: root.placeholderText
            color: root.placeholderTextColor
            Accessible.ignored: true
        }

        LineText {
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width
            visible: root.shortened
            look: root.look
            text: root.displayText
            Accessible.ignored: true
        }
    }

    PastedText {
        id: pasted
    }

    TextMenu {
        id: menu

        anchors.fill: parent
        field: root
        secret: root.secret
        onPasteRequested: root.pasteText()
    }
}
