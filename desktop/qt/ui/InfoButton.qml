// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

// Explains a setting in a dialog. Each of the `texts` is a paragraph.
IconButton {
    id: root

    required property list<string> texts
    property string heading: ""
    // They are from `Tr.now.styled`.
    property bool marked: false
    property bool explains: false
    // All of it, as it is read to screen readers.
    readonly property string spokenText: marked ? plain.text : texts.join(" ")

    iconName: "icon-info-circle"
    text: Tr.now.text("accessibility", "More information")
    onClicked: explains = true

    PlainText {
        id: plain

        marked: root.marked ? root.texts.join(" ") : ""
    }

    Dialog {
        shown: root.explains
        title: root.heading
        name: root.heading !== "" ? root.heading : root.spokenText
        iconName: "icon-info-circle"
        onCancelRequested: root.explains = false

        Repeater {
            model: root.texts

            MarkedText {
                required property string modelData

                Layout.fillWidth: true
                look: Theme.dialogText
                color: Theme.value
                textFormat: root.marked ? Text.StyledText : Text.PlainText
                text: modelData
            }
        }

        buttons: ActionButton {
            slim: true
            raised: true
            text: Tr.now.text("", "Got it!")
            onClicked: root.explains = false
        }
    }
}
