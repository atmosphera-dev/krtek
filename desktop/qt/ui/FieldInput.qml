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
    // A field drops line breaks. With this, text of several lines is given to `linesPasted` instead.
    property bool splitsLines: false

    // Text that is cut is shown with "..." while nobody types in it.
    readonly property bool shortened: !activeFocus && !secret && contentWidth > textWidth

    readonly property real textWidth: width - leftPadding - rightPadding
    readonly property real textHeight: height - topPadding - bottomPadding

    signal edited(value: string)
    signal linesPasted(text: string, start: int, end: int)

    function showValue() {
        if (text === value)
            return;
        const caret = cursorPosition;
        text = value;
        cursorPosition = Math.min(caret, length);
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
    persistentSelection: menu.visible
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

    cursorDelegate: Rectangle {
        id: caret

        width: 1
        color: Theme.hatYellow
        visible: root.cursorVisible

        SequentialAnimation on opacity {
            running: root.cursorVisible && Application.styleHints.cursorFlashTime > 0
            loops: Animation.Infinite
            PropertyAction { value: 1 }
            PauseAnimation { duration: Application.styleHints.cursorFlashTime / 2 }
            PropertyAction { value: 0 }
            PauseAnimation { duration: Application.styleHints.cursorFlashTime / 2 }
        }

        // Not in the middle of a blink while the user types.
        Connections {
            target: root
            function onCursorPositionChanged() { caret.opacity = 1; }
        }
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
            horizontalAlignment: root.horizontalAlignment
            Accessible.ignored: true
        }

        LineText {
            anchors.verticalCenter: parent.verticalCenter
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

    Item {
        id: pointer
    }

    TapHandler {
        acceptedButtons: Qt.RightButton
        onTapped: point => {
            pointer.x = point.position.x;
            pointer.y = point.position.y;
            root.forceActiveFocus(Qt.MouseFocusReason);
            menu.openFor(pointer, false);
        }
    }

    Menu {
        id: menu

        toTheRight: true

        MenuOption {
            text: Tr.now.text("", "Cut")
            enabled: root.selectedText !== "" && !root.secret && !root.readOnly
            onTriggered: root.cut()
        }

        MenuOption {
            text: Tr.now.text("", "Copy")
            enabled: root.selectedText !== "" && !root.secret
            onTriggered: root.copy()
        }

        MenuOption {
            text: Tr.now.text("", "Paste")
            enabled: !root.readOnly
            onTriggered: root.pasteText()
        }

        MenuDivider {}

        MenuOption {
            text: Tr.now.text("", "Select All")
            enabled: root.length > 0
            onTriggered: root.selectAll()
        }
    }
}
