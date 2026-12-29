// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// A question over the whole window.
Dialog {
    id: root

    property string text: ""
    // Takes the place of `text`, so that the buttons stay under the mouse.
    property string errorText: ""
    required property string cancelText
    required property string confirmText
    property bool destructive: false
    property bool confirmEnabled: true
    // See `ActionButton`.
    property bool slim: false

    signal confirmed

    DialogText {
        id: message

        visible: text !== ""
        text: root.errorText !== "" ? root.errorText : root.text
        color: root.errorText !== "" ? Theme.nosePink : Theme.value
        Accessible.role: root.errorText !== "" ? Accessible.AlertMessage : Accessible.StaticText
    }

    buttons: ButtonPair {
        ActionButton {
            kind: ActionButton.Cancel
            raised: true
            slim: root.slim
            text: root.cancelText
            onClicked: root.cancelRequested()
        }

        ActionButton {
            kind: root.destructive ? ActionButton.Destructive : ActionButton.Main
            raised: true
            slim: root.slim
            text: root.confirmText
            enabled: root.confirmEnabled
            onClicked: root.confirmed()
        }
    }
}
