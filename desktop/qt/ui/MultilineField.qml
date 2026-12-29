// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

// A field for a text of several lines, in the look of `FilledField`. It is as high as its text, so that
// only the page scrolls.
FocusScope {
    id: root

    required property string label
    property string value: ""
    property bool readOnly: false
    property int leastHeight: 230
    // For a form that keeps its own text, see `FormText`.
    property string fieldName: ""
    property bool keepsText: false
    property alias typed: input.text

    readonly property bool labelAbove: input.length > 0 || input.activeFocus || input.preeditText !== ""

    signal edited(value: string)

    function focusInput() {
        input.forceActiveFocus(Qt.TabFocusReason);
    }

    // Empty, also for undo.
    function forget() {
        input.text = "";
        lines.forgetUndo();
    }

    function showValue() {
        if (keepsText || input.text === value)
            return;
        const caret = input.cursorPosition;
        input.text = value;
        input.cursorPosition = Math.min(caret, input.length);
    }

    Layout.fillWidth: true
    implicitWidth: 120
    implicitHeight: Math.max(leastHeight, input.implicitHeight) + 1
    opacity: enabled ? 1 : Theme.dimmed
    onValueChanged: showValue()
    Component.onCompleted: showValue()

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
        color: input.activeFocus ? Theme.hatYellow : Theme.value
    }

    TextEdit {
        id: input

        readonly property real above: Theme.body.leading + Theme.body.metrics.ascent - lines.baseline

        anchors.fill: parent
        anchors.bottomMargin: 1
        focus: true
        activeFocusOnTab: true
        font: Theme.body.font
        color: Theme.ink
        selectionColor: Theme.hatYellow
        selectedTextColor: Theme.background
        textFormat: TextEdit.PlainText
        wrapMode: TextEdit.Wrap
        readOnly: root.readOnly
        selectByMouse: true
        persistentSelection: menu.opened
        inputMethodHints: Qt.ImhNoAutoUppercase | Qt.ImhNoPredictiveText
        leftPadding: 16
        rightPadding: 16
        topPadding: 24 + above
        bottomPadding: 9 - above
        cursorDelegate: TextCaret {
            shown: input.cursorVisible
            position: input.cursorPosition
        }
        Accessible.role: Accessible.EditableText
        Accessible.name: root.label
        Accessible.multiLine: true
        Accessible.readOnly: root.readOnly
        // Tab goes on to the next control, as everywhere.
        Keys.priority: Keys.BeforeItem
        Keys.onTabPressed: nextItemInFocusChain(true).forceActiveFocus(Qt.TabFocusReason)
        Keys.onBacktabPressed: nextItemInFocusChain(false).forceActiveFocus(Qt.BacktabFocusReason)
        onTextChanged: {
            if (root.keepsText || text !== root.value)
                root.edited(text);
        }

        TextLines {
            id: lines

            document: input.textDocument
            height: Theme.body.lineHeight
        }

        TextMenu {
            id: menu

            anchors.fill: parent
            field: input
            onPasteRequested: input.paste()
        }

        HoverHandler {
            cursorShape: Qt.IBeamCursor
        }
    }

    LineText {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.leftMargin: 16
        anchors.rightMargin: 16
        anchors.top: parent.top
        anchors.topMargin: root.labelAbove ? 8 : 17
        look: root.labelAbove ? Theme.small : Theme.body
        text: root.label
        color: Theme.ink
        Accessible.ignored: true
    }
}
