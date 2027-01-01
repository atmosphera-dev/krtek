// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

// A box for a long text, which scrolls in it. It shows `value`, and asks for another one while the user types.
// One that is `readOnly` can still be selected and copied.
FocusScope {
    id: root

    required property string label
    property string value: ""
    property string placeholderText: ""
    property bool readOnly: false
    property TextStyle look: Theme.body

    signal edited(value: string)

    function showValue() {
        if (input.text === value)
            return;
        const caret = input.cursorPosition;
        input.text = value;
        input.cursorPosition = Math.min(caret, input.length);
    }

    Layout.fillWidth: true
    Layout.fillHeight: true
    implicitWidth: 200
    implicitHeight: 200
    onValueChanged: showValue()
    Component.onCompleted: showValue()

    Rectangle {
        anchors.fill: parent
        radius: Theme.radius
        color: Theme.panel
        border.width: input.activeFocus ? Theme.focusWidth : 1
        border.color: input.activeFocus ? Theme.hatYellow : Theme.edge
    }

    ScrollArea {
        id: area

        anchors.fill: parent
        anchors.margins: Theme.focusWidth
        // Its height never comes from what is in it.
        implicitHeight: 0
        contentHeight: input.height

        TextEdit {
            id: input

            readonly property string placeholderText: root.placeholderText
            readonly property real above: root.look.leading + root.look.metrics.ascent - lines.baseline

            width: area.viewWidth
            // Below the text it is a field too.
            height: Math.max(implicitHeight, area.height)
            focus: true
            activeFocusOnTab: true
            font: root.look.font
            color: Theme.ink
            selectionColor: Theme.hatYellow
            selectedTextColor: Theme.background
            textFormat: TextEdit.PlainText
            wrapMode: TextEdit.Wrap
            readOnly: root.readOnly
            selectByMouse: true
            persistentSelection: menu.opened
            inputMethodHints: Qt.ImhNoAutoUppercase | Qt.ImhNoPredictiveText
            leftPadding: 15
            rightPadding: 15
            topPadding: 13 + above
            bottomPadding: 13 - above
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
                if (text !== root.value)
                    root.edited(text);
            }
            // The height of the text follows a little later.
            onCursorRectangleChanged: Qt.callLater(area.show, typedLine)
            // With the focus all of the field was shown, which can be longer than the box.
            onActiveFocusChanged: {
                if (activeFocus)
                    Qt.callLater(area.show, typedLine);
            }

            LineText {
                x: input.leftPadding
                y: 13
                width: input.width - input.leftPadding - input.rightPadding
                visible: input.length === 0 && input.preeditText === ""
                look: root.look
                text: input.placeholderText
                color: Theme.value
                Accessible.ignored: true
            }

            Item {
                id: typedLine

                y: input.cursorRectangle.y
                width: 1
                height: input.cursorRectangle.height
            }

            TextLines {
                id: lines

                document: input.textDocument
                height: root.look.lineHeight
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
    }
}
