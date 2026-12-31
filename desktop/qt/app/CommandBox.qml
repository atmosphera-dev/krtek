// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// Commands for a terminal, each on its own line, with a button that copies all of them.
TextCard {
    id: root

    required property string commands
    readonly property bool copied: mark.copied

    onCopiedChanged: {
        if (copied)
            Accessible.announce(note.text);
    }
    // It has been about the other ones.
    onCommandsChanged: mark.forget()

    CopyMark {
        id: mark
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 8

        SelectableText {
            id: command

            Layout.fillWidth: true
            activeFocusOnTab: true
            look: Theme.strongText
            text: root.commands

            FocusRing {
                visible: command.activeFocus
                innerRadius: 4
            }
        }

        // As high as both, with the button in the middle. The word hangs below it and has its space from the start.
        Item {
            Layout.alignment: Qt.AlignVCenter
            implicitWidth: Math.max(button.implicitWidth, note.implicitWidth)
            implicitHeight: button.implicitHeight + note.implicitHeight

            IconButton {
                id: button

                objectName: "copy"
                anchors.centerIn: parent
                iconName: root.copied ? "check" : "content-copy"
                text: Tr.now.text("", "Copy")
                description: root.commands
                onClicked: mark.copy(root.commands)
            }

            UiText {
                id: note

                anchors.top: button.bottom
                anchors.horizontalCenter: button.horizontalCenter
                look: Theme.small
                color: Theme.value
                text: Tr.now.text("", "Copied")
                opacity: root.copied ? 1 : 0
                Accessible.ignored: !root.copied
            }
        }
    }
}
