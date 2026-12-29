// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property VoucherController controller

    title: Tr.now.text("connect-view", "Redeem voucher")
    announcement: controller.state.status

    ColumnLayout {
        Layout.fillWidth: true
        Layout.minimumHeight: root.bodyHeight
        spacing: Theme.groupGap

        ColumnLayout {
            Layout.fillWidth: true
            Layout.topMargin: 4
            spacing: 4

            UiText {
                look: Theme.strongText
                text: Tr.now.text("connect-view", "Enter voucher code")
                Accessible.ignored: true
            }

            CodeField {
                label: Tr.now.text("connect-view", "Enter voucher code")
                readOnly: root.controller.state.isSending
                invalid: false
                value: root.controller.code
                hint: root.controller.state.status
                onEdited: value => root.controller.typeCode(value)
                onAccepted: root.controller.send()
            }

            RowLayout {
                Layout.topMargin: 4
                Layout.minimumHeight: 20
                spacing: 8
                Accessible.role: Accessible.AlertMessage
                Accessible.name: status.text

                Spinner {
                    visible: root.controller.state.isSending
                    size: 16
                }

                UiText {
                    id: status

                    Layout.fillWidth: true
                    look: Theme.strongText
                    text: root.controller.state.status
                    color: root.controller.state.isSending ? Theme.ink : Theme.nosePink
                    wrapMode: Text.Wrap
                    Accessible.ignored: true
                }
            }

            Note {
                Layout.topMargin: 12
                visible: text !== ""
                text: root.controller.state.hint
                Accessible.role: Accessible.StaticText
                Accessible.name: text
            }
        }

        Item {
            Layout.fillHeight: true
        }

        ActionButton {
            slim: true
            kind: ActionButton.Main
            text: Tr.now.text("redeem-voucher-view", "Redeem")
            enabled: root.controller.state.canSend
            onClicked: root.controller.send()
        }

        ActionButton {
            slim: true
            text: Tr.now.text("", "Cancel")
            onClicked: root.controller.cancel()
        }
    }
}
