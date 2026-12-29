// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// The devices of the account, with the way to remove them.
ColumnLayout {
    id: root

    required property DeviceList devices

    Layout.fillWidth: true
    visible: !devices.isEmpty
    spacing: Theme.groupGap

    Group {
        visible: root.devices.currentName !== ""

        DeviceRow {
            name: root.devices.currentName
            created: root.devices.currentCreated
        }
    }

    Group {
        visible: others.count > 0

        Repeater {
            id: others

            model: root.devices

            DeviceRow {
                required property int index

                required name
                required created
                required removing
                required removeName
                onRemoveRequested: root.devices.askToRemove(index)
            }
        }
    }

    ConfirmDialog {
        slim: true
        shown: root.devices.asks
        title: ""
        name: question.spokenText
        iconName: "icon-info-circle"
        cancelText: Tr.now.text("", "Back")
        confirmText: Tr.now.text("device-management", "Remove")
        destructive: true
        onCancelRequested: root.devices.keep()
        onConfirmed: root.devices.remove()

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            MarkedText {
                id: question

                Layout.fillWidth: true
                look: Theme.dialogText
                color: Theme.value
                text: root.devices.question
            }

            DialogText {
                look: Theme.strongDialogText
                text: Tr.now.text("device-management", "The device will be removed from the list and logged out.")
            }
        }
    }

    Dialog {
        shown: root.devices.hasFailed
        title: ""
        name: failure.text
        iconName: "negative"
        iconMargin: 0
        onCancelRequested: root.devices.closeFailure()
        buttons: ActionButton {
            slim: true
            raised: true
            text: Tr.now.text("", "Close")
            onClicked: root.devices.closeFailure()
        }

        DialogText {
            id: failure

            text: Tr.now.text("device-management", "Failed to remove device")
        }
    }
}
