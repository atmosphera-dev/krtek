// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// Asks for the name of a list of places.
Dialog {
    id: root

    required property SelectLocationController controller
    readonly property string label: controller.isNewList ? Tr.now.text("custom-list-feature", "Create list") : Tr.now.text("custom-list-feature", "Edit list name")

    shown: controller.namesList
    title: ""
    name: label
    initialFocus: field
    onCancelRequested: controller.cancelName()
    // Behind the name that is there.
    onAboutToShow: field.cursorPosition = field.length

    ColumnLayout {
        spacing: 8

        UiText {
            look: Theme.strongText
            text: root.label
            color: Theme.value
            Accessible.ignored: true
        }

        SmallField {
            id: field

            label: root.label
            value: root.controller.listName
            hint: help.text
            maximumLength: root.controller.longestName
            invalid: root.controller.isNameWrong
            // What is typed now would be lost.
            readOnly: root.controller.isSavingName
            onEdited: text => root.controller.typeName(text)
            onAccepted: root.controller.saveName()
        }

        DialogText {
            id: help

            text: root.controller.nameHint
            live: true
        }
    }

    buttons: ButtonPair {
        ActionButton {
            kind: ActionButton.Cancel
            raised: true
            text: Tr.now.text("", "Cancel")
            onClicked: root.controller.cancelName()
        }

        ActionButton {
            kind: ActionButton.Main
            raised: true
            text: root.controller.isNewList ? Tr.now.text("", "Create") : Tr.now.text("", "Save")
            enabled: root.controller.canSaveName
            onClicked: root.controller.saveName()
        }
    }
}
