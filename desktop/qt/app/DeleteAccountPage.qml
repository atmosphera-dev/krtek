// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property DeleteAccountController controller
    property bool agreed: false

    title: Tr.now.text("", "Delete account")

    ColumnLayout {
        Layout.fillWidth: true
        Layout.minimumHeight: root.bodyHeight
        spacing: Theme.groupGap

        ColumnLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 4
            Layout.rightMargin: 4
            spacing: 4

            BodyText {
                text: Tr.now.text("", "You are about to delete your Mullvad VPN account.")
            }

            BodyText {
                text: Tr.now.text("", "Deleting your account:")
            }

            BulletList {
                look: Theme.body
                color: Theme.ink
                texts: [
                    Tr.now.text("", "You will lose access to this account on all devices."),
                    Tr.now.text("", "Any remaining time will be null and void."),
                    Tr.now.text("", "Refunds will not be possible."),
                    Tr.now.text("", "Account recovery will not be possible.")
                ]
            }

            BodyText {
                Layout.topMargin: 16
                look: Theme.title
                text: Tr.now.text("", "Deleting your account cannot be undone.")
            }
        }

        Item {
            Layout.fillHeight: true
        }

        Checkbox {
            Layout.fillWidth: true
            Layout.leftMargin: 4
            Layout.rightMargin: 4
            look: Theme.body
            gap: 12
            text: Tr.now.text("", "By checking this box I agree to the risks involved with deleting my account")
            on: root.agreed
            onChangeRequested: on => root.agreed = on
        }

        ActionButton {
            kind: ActionButton.Main
            text: Tr.now.text("", "Continue")
            enabled: root.agreed
            onClicked: root.controller.goOn()
        }
    }
}
