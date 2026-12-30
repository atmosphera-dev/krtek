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
        spacing: 0

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: false
            spacing: Theme.compact ? Theme.sectionGap : Theme.groupGap

            BodyText {
                look: Theme.title
                text: Tr.now.text("", "You are about to delete your Mullvad VPN account.")
            }

            Heading {
                leftPadding: 0
                text: Tr.now.text("", "Deleting your account:")
            }

            Group {
                Accessible.ignored: false
                Accessible.role: Accessible.List

                ReadingRow {
                    glyph: "device-hub"
                    text: Tr.now.text("", "You will lose access to this account on all devices.")
                }
                ReadingRow {
                    glyph: "account-circle"
                    text: Tr.now.text("", "Any remaining time will be null and void.")
                }
                ReadingRow {
                    glyph: "block"
                    text: Tr.now.text("", "Refunds will not be possible.")
                }
                ReadingRow {
                    glyph: "lock"
                    text: Tr.now.text("", "Account recovery will not be possible.")
                }
            }

            WarningCard {
                title: Tr.now.text("", "Deleting your account cannot be undone.")
            }
        }

        Item {
            Layout.fillHeight: true
            Layout.minimumHeight: Theme.compact ? Theme.sectionGap : Theme.groupGap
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
            Layout.topMargin: Theme.groupGap
            kind: ActionButton.Main
            text: Tr.now.text("", "Continue")
            enabled: root.agreed
            onClicked: root.controller.goOn()
        }
    }
}
