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

    // What the field keeps free. The line of text is in the middle of the rest.
    property real spaceAbove: 0
    property real spaceBelow: 0

    readonly property real textWidth: width - leftPadding - rightPadding
    readonly property real lineTop: spaceAbove + Math.floor((height - spaceAbove - spaceBelow - look.lineHeight) / 2)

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
    // Where a `UiText` has its letters. By itself Qt puts the letters into the middle, and not their line.
    topPadding: lineTop + look.leading
    verticalAlignment: TextInput.AlignTop
    font: look.font
    color: shortened ? "transparent" : Theme.ink
    selectionColor: Theme.hatYellow
    selectedTextColor: Theme.background
    echoMode: secret ? TextInput.Password : TextInput.Normal
    passwordCharacter: "\u2022"
    inputMethodHints: Qt.ImhNoAutoUppercase | Qt.ImhNoPredictiveText | (secret ? Qt.ImhSensitiveData : Qt.ImhNone)
    selectByMouse: true
    persistentSelection: menu.opened
    hoverEnabled: true
    clip: true
    // Qt doesn't tell the name of a password field.
    Accessible.name: label
    // What is in the empty field says how a value looks, or that there need not be one.
    Accessible.description: [secret ? label : "", problemText !== "" ? problemText : hint, length === 0 && placeholderText !== label ? placeholderText : ""].join(" ").trim()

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
        y: root.lineTop
        width: root.textWidth
        height: root.look.lineHeight

        LineText {
            width: parent.width
            visible: root.length === 0 && root.preeditText === ""
            look: root.look
            text: root.placeholderText
            color: root.placeholderTextColor
            horizontalAlignment: root.horizontalAlignment
            Accessible.ignored: true
        }

        LineText {
            width: parent.width
            visible: root.shortened
            look: root.look
            text: root.displayText
            horizontalAlignment: root.horizontalAlignment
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
