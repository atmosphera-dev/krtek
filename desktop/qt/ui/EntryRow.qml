// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// An entry of a list that the user makes. Pressed, it becomes a field, if the page wants that. `open` says
// whether it is one.
FocusScope {
    id: root

    property string text: ""
    property bool open: false
    // What the button at the end does, for screen readers. Without it the icon belongs to the row.
    property string buttonText: ""
    property string buttonIcon: "icon-cross-circle"

    // Of the field.
    property string placeholder: ""
    property bool invalid: false
    property string draft: text

    signal clicked
    signal buttonPressed
    signal typed
    signal submitted(text: string)
    // The user wants to go on without the field.
    signal closeRequested

    function focusField() {
        field.forceActiveFocus(Qt.TabFocusReason);
        field.cursorPosition = field.length;
    }

    onOpenChanged: {
        const hadFocus = activeFocus;
        draft = text;
        if (open)
            focusField();
        else if (hadFocus)
            entry.forceActiveFocus(Qt.TabFocusReason);
    }
    Component.onCompleted: {
        if (open)
            focusField();
    }
    onInvalidChanged: {
        if (invalid)
            focusField();
    }

    Layout.fillWidth: true
    implicitWidth: 200
    implicitHeight: Theme.rowHeight

    RowFrame {
        anchors.fill: parent
        visible: !root.open
        place: root.RowPlace
        level: 1
        hovered: entry.hovered && entry.enabled
        pressed: entry.down

        FocusRing {
            visible: entry.visualFocus
            gap: -3
        }
    }

    RowLayout {
        anchors.fill: parent
        anchors.rightMargin: 8
        visible: !root.open
        spacing: 0

        BaseButton {
            id: entry

            Layout.fillWidth: true
            Layout.fillHeight: true
            focus: true
            leftPadding: 48
            text: root.text
            onClicked: root.clicked()

            contentItem: LineText {
                look: Theme.body
                text: root.text
                verticalAlignment: Text.AlignVCenter
                Accessible.ignored: true
            }

            background: null
        }

        Icon {
            visible: root.buttonText === ""
            glyph: root.buttonIcon
            color: Theme.value
        }

        IconButton {
            visible: root.buttonText !== ""
            iconName: root.buttonIcon
            text: root.buttonText
            description: root.text
            color: Theme.value
            hoverColor: Theme.ink
            onClicked: root.buttonPressed()
        }
    }

    Rectangle {
        anchors.fill: parent
        visible: root.open
        color: Theme.background
        border.width: 2
        border.color: Theme.hatYellow

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 48
            anchors.rightMargin: 16
            spacing: 0

            FieldInput {
                id: field

                Layout.fillWidth: true
                implicitHeight: 44
                label: root.placeholder
                placeholderText: root.placeholder
                look: Theme.body
                value: root.draft
                color: root.invalid ? Theme.nosePink : Theme.ink
                onEdited: text => {
                    root.draft = text;
                    root.typed();
                }
                onAccepted: root.submitted(root.draft)
                Keys.onEscapePressed: root.closeRequested()
            }

            IconButton {
                iconName: "icon-checkmark-circle"
                text: Tr.now.text("", "Save")
                color: Theme.value
                hoverColor: Theme.ink
                onClicked: root.submitted(root.draft)
            }
        }
    }
}
