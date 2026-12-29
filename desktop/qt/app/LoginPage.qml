// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// Everything keeps its place while somebody logs in.
PageFrame {
    id: root

    required property LoginController controller
    property bool numberHidden: false

    title: controller.state.title
    announcement: title
    initialFocus: number

    Connections {
        target: root.controller

        function onLoginFailed() {
            number.focusInput();
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        spacing: 8

        AccountField {
            id: number

            label: Tr.now.text("account-view", "Account number")
            hint: root.controller.state.status
            value: root.controller.number
            numberHidden: root.numberHidden
            invalid: root.controller.state.isNumberWrong
            canType: root.controller.state.canType
            onEdited: value => root.controller.typeNumber(value)
            onHideRequested: hidden => root.numberHidden = hidden
            onAccepted: root.controller.logIn()
        }

        StatusLine {
            Layout.leftMargin: busy ? 4 : 0
            text: root.controller.state.status
            busy: root.controller.state.isWaiting
            failed: root.controller.state.hasFailed
        }

        Item {
            Layout.fillWidth: true
            implicitHeight: 48
            visible: root.controller.state.hasPlaceForSaved

            SavedChip {
                visible: root.controller.state.savedNumber !== ""
                enabled: root.controller.state.canType
                text: root.controller.state.savedNumber
                name: root.controller.state.savedName
                removeText: root.controller.state.forgetName
                onChosen: root.controller.useSavedNumber()
                onRemoveRequested: root.controller.forgetSavedNumber()
            }
        }
    }

    ActionButton {
        slim: true
        kind: ActionButton.Main
        text: Tr.now.text("", "Log in")
        enabled: root.controller.state.canLogIn
        onClicked: root.controller.logIn()
    }

    RowLayout {
        spacing: 16

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1
            color: Theme.controlOutline
        }

        UiText {
            text: Tr.now.text("login-view", "Or")
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1
            color: Theme.controlOutline
        }
    }

    TextAction {
        Layout.alignment: Qt.AlignHCenter
        text: Tr.now.text("login-view", "Create new account")
        enabled: root.controller.state.canCreate
        onClicked: root.controller.createAccount()
    }

    ConfirmDialog {
        slim: true
        shown: root.controller.asksToForget
        title: ""
        name: text
        iconName: "icon-alert-circle"
        text: Tr.now.text("login-view", "Removing the saved account number from this device cannot be undone.")
        cancelText: Tr.now.text("", "Cancel")
        confirmText: Tr.now.text("", "Remove")
        destructive: true
        onCancelRequested: root.controller.closeQuestion()
        onConfirmed: root.controller.confirmForgetting()

        DialogText {
            text: Tr.now.text("login-view", "Do you want to remove the saved account number?")
        }
    }

    ConfirmDialog {
        slim: true
        shown: root.controller.asksToCreate
        title: ""
        name: text
        iconName: "icon-alert-circle"
        text: Tr.now.text("login-view", "You already have a saved account number, by creating a new account the saved account number will be removed from this device. This cannot be undone.")
        cancelText: Tr.now.text("", "Cancel")
        confirmText: Tr.now.text("login-view", "Create new account")
        onCancelRequested: root.controller.closeQuestion()
        onConfirmed: root.controller.confirmCreating()

        DialogText {
            text: Tr.now.text("login-view", "Do you want to create a new account?")
        }
    }
}
