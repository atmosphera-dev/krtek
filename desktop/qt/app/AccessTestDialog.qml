// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// Tells how the test of a method goes before it is saved. Nothing in it moves, and both buttons are always
// there. Otherwise Save would appear under the mouse when the test fails.
Dialog {
    id: root

    required property AccessMethodController controller
    readonly property int stage: controller.testStage
    // It stays while the dialog fades away.
    property int lastStage: AccessMethodController.Unreachable
    readonly property bool failed: lastStage === AccessMethodController.Unreachable

    onStageChanged: {
        if (stage !== AccessMethodController.None)
            lastStage = stage;
    }

    shown: stage !== AccessMethodController.None
    title: ""
    name: titles.spokenText
    busy: lastStage === AccessMethodController.Running
    iconName: failed ? "negative" : "positive"
    iconMargin: 0
    onCancelRequested: controller.cancelTest()

    ColumnLayout {
        spacing: 8

        SteadyText {
            id: titles

            look: Theme.title
            color: Theme.ink
            texts: [
                Tr.now.text("api-access-methods-view", "Testing method..."),
                root.controller.isNew ? Tr.now.text("api-access-methods-view", "API reachable, adding method…") : Tr.now.text("api-access-methods-view", "API reachable, saving method…"),
                root.controller.isNew ? Tr.now.text("api-access-methods-view", "API unreachable, add anyway?") : Tr.now.text("api-access-methods-view", "API unreachable, save anyway?")
            ]
            shown: root.lastStage - AccessMethodController.Running
        }

        SteadyText {
            look: Theme.dialogText
            texts: [root.controller.isNew ? Tr.now.text("api-access-methods-view", "The API could not be reached using the %(name)s method.", { name: root.controller.fields.name }) : Tr.now.text("api-access-methods-view", "Clicking “%(save)s” changes the in use method.", { save: Tr.now.text("", "Save") })]
            shown: root.failed ? 0 : -1
        }
    }

    buttons: ButtonPair {
        ActionButton {
            kind: ActionButton.Cancel
            raised: true
            text: Tr.now.text("", "Cancel")
            enabled: root.lastStage !== AccessMethodController.Reachable
            onClicked: root.controller.cancelTest()
        }

        ActionButton {
            kind: ActionButton.Main
            raised: true
            text: Tr.now.text("", "Save")
            enabled: root.failed
            onClicked: root.controller.saveAnyway()
        }
    }
}
