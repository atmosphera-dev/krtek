// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property AccountController controller
    property bool numberHidden: true

    title: Tr.now.text("account-view", "Account")
    announcement: controller.copyMark.copied ? Tr.now.text("", "Copied Mullvad account number to clipboard") : ""
    actions: IconButton {
        id: more

        iconName: "more-vert"
        text: Tr.now.text("", "More actions")
        onClicked: menu.openFor(more, visualFocus)

        Menu {
            id: menu

            MenuOption {
                iconName: "icon-trash"
                text: Tr.now.text("", "Delete account")
                onTriggered: root.controller.openDeleteAccount()
            }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        Layout.minimumHeight: root.bodyHeight
        spacing: Theme.groupGap

        Group {
            AccountRow {
                label: Tr.now.text("device-management", "Device name")

                LineText {
                    Layout.fillWidth: true
                    look: Theme.body
                    text: root.controller.state.deviceName
                }

                LinkButton {
                    text: Tr.now.text("account-view", "Manage devices")
                    onClicked: root.controller.openDevices()
                }
            }

            AccountRow {
                label: Tr.now.text("account-view", "Account number")

                Item {
                    Layout.fillWidth: true
                    implicitHeight: shownNumber.implicitHeight

                    UiText {
                        visible: root.numberHidden
                        look: Theme.hiddenDigits
                        text: root.controller.state.hiddenNumber
                        Accessible.ignored: true
                    }

                    SelectableText {
                        id: shownNumber

                        width: parent.width
                        visible: !root.numberHidden
                        look: Theme.digits
                        text: root.controller.state.number
                    }
                }

                RowLayout {
                    Layout.rightMargin: 6
                    spacing: 20

                    IconButton {
                        iconName: root.numberHidden ? "visibility" : "visibility-off"
                        text: root.numberHidden ? Tr.now.text("accessibility", "Show account number")
                            : Tr.now.text("accessibility", "Hide account number")
                        onClicked: root.numberHidden = !root.numberHidden
                    }

                    IconButton {
                        iconName: root.controller.copyMark.copied ? "check" : "content-copy"
                        text: Tr.now.text("accessibility", "Copy account number")
                        onClicked: root.controller.copyNumber()
                    }
                }
            }

            AccountRow {
                label: Tr.now.text("account-view", "Paid until")

                LineText {
                    Layout.fillWidth: true
                    look: Theme.body
                    text: root.controller.state.paidUntil
                    color: root.controller.state.isOver ? Theme.nosePink : Theme.ink
                }

                LinkButton {
                    text: Tr.now.text("", "Add time")
                    onClicked: root.controller.openAddTime()
                }
            }
        }

        Item {
            Layout.fillHeight: true
        }

        ActionButton {
            kind: ActionButton.OutlinedDanger
            text: Tr.now.text("account-view", "Log out")
            enabled: !root.controller.isLoggingOut
            onClicked: root.controller.logOut()
        }
    }
}
