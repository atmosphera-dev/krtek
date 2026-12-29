// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property AddTimeController controller
    property bool explainsDevice: false

    title: controller.state.title
    announcement: controller.copyMark.copied ? Tr.now.text("", "Copied Mullvad account number to clipboard") : ""

    ColumnLayout {
        Layout.fillWidth: true
        Layout.minimumHeight: root.bodyHeight
        spacing: Theme.groupGap

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            Note {
                visible: root.controller.state.isNewAccount
                color: Theme.ink
                text: Tr.now.text("connect-view", "Here’s your account number. Save it!")
                Accessible.role: Accessible.StaticText
                Accessible.name: text
            }

            RowLayout {
                Layout.minimumHeight: 50
                visible: root.controller.state.isNewAccount
                spacing: 16

                SelectableText {
                    Layout.fillWidth: true
                    look: Theme.newNumber
                    text: root.controller.state.accountNumber
                }

                IconButton {
                    iconName: root.controller.copyMark.copied ? "icon-checkmark" : "icon-copy"
                    color: root.controller.copyMark.copied ? Theme.grassGreen : Theme.ink
                    text: Tr.now.text("accessibility", "Copy account number")
                    onClicked: root.controller.copyNumber()
                }
            }

            RowLayout {
                Layout.bottomMargin: 16
                visible: root.controller.state.isNewAccount
                spacing: 4

                UiText {
                    text: root.controller.state.deviceName
                    Accessible.role: Accessible.StaticText
                    Accessible.name: text
                }

                IconButton {
                    iconName: "icon-info-circle"
                    iconSize: 18
                    text: Tr.now.text("accessibility", "More information")
                    onClicked: root.explainsDevice = true
                }
            }

            Note {
                text: root.controller.state.message
                Accessible.role: Accessible.StaticText
                Accessible.name: text
            }
        }

        Item {
            Layout.fillHeight: true
        }

        ActionButton {
            slim: true
            kind: ActionButton.Destructive
            visible: root.controller.state.hasDisconnect
            enabled: !root.controller.isDisconnecting
            text: Tr.now.text("connect-view", "Disconnect")
            onClicked: root.controller.disconnectMullvad()
        }

        ActionButton {
            slim: true
            kind: ActionButton.Main
            iconName: "icon-external"
            enabled: root.controller.state.canBuy && !root.controller.isOpening
            text: root.controller.state.buyText
            description: Tr.now.text("accessibility", "Opens externally")
            onClicked: root.controller.buy()
        }

        ActionButton {
            slim: true
            kind: ActionButton.Main
            text: Tr.now.text("connect-view", "Redeem voucher")
            onClicked: root.controller.openVoucher()
        }
    }

    Dialog {
        shown: root.controller.asksAboutLockdown
        title: ""
        name: lockdownText.text
        iconName: "icon-alert-circle"
        onCancelRequested: root.controller.closeQuestion()
        buttons: ActionButton {
            slim: true
            raised: true
            text: Tr.now.text("", "Close")
            onClicked: root.controller.closeQuestion()
        }

        DialogText {
            id: lockdownText

            text: Tr.now.text("connect-view", "You need to disable \"Lockdown mode\" in order to access the Internet to add time.")
        }

        DialogText {
            text: Tr.now.text("connect-view", "Remember, turning it off will allow network traffic while the VPN is disconnected until you turn it back on under Advanced settings.")
        }

        SwitchRow {
            leftPadding: 17
            rightPadding: 9
            title: Tr.now.text("vpn-settings-view", "Lockdown mode")
            on: root.controller.lockdownMode
            onChangeRequested: on => root.controller.setLockdownMode(on)
        }
    }

    Dialog {
        shown: root.explainsDevice
        title: ""
        name: deviceText.text
        iconName: "icon-info-circle"
        onCancelRequested: root.explainsDevice = false
        buttons: ActionButton {
            slim: true
            raised: true
            text: Tr.now.text("", "Got it!")
            onClicked: root.explainsDevice = false
        }

        DialogText {
            id: deviceText

            text: Tr.now.text("device-management", "This is the name assigned to the device. Each device logged in on a Mullvad account gets a unique name that helps you identify it when you manage your devices in the app or on the website.")
        }

        DialogText {
            text: Tr.now.text("device-management", "You can have up to 5 devices logged in on one Mullvad account.")
        }

        DialogText {
            text: Tr.now.text("device-management", "If you log out, the device and the device name is removed. When you log back in again, the device will get a new name.")
        }
    }
}
