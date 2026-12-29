// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick

// Explains a setting in a dialog. Each of the `texts` is a paragraph.
IconButton {
    id: root

    required property list<string> texts
    property bool explains: false

    iconName: "icon-info-circle"
    text: Tr.now.text("accessibility", "More information")
    onClicked: explains = true

    Dialog {
        shown: root.explains
        title: ""
        name: root.texts[0]
        iconName: "icon-info-circle"
        onCancelRequested: root.explains = false

        Repeater {
            model: root.texts

            DialogText {
                required property string modelData

                text: modelData
            }
        }

        buttons: ActionButton {
            raised: true
            text: Tr.now.text("", "Got it!")
            onClicked: root.explains = false
        }
    }
}
