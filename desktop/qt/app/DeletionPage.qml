// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// The last page before the account is gone.
PageFrame {
    id: root

    required property DeletionController controller
    property bool numberHidden: true

    title: Tr.now.text("", "Delete account")
    locked: controller.isDeleting
    footer: EditorFooter {
        cancelText: Tr.now.text("", "Cancel")
        saveText: Tr.now.text("", "Delete")
        errorText: root.controller.problem
        destructive: true
        onCancelRequested: root.controller.cancel()
        onSaveRequested: root.controller.deleteAccount()
    }

    ColumnLayout {
        Layout.fillWidth: true
        Layout.leftMargin: 4
        Layout.rightMargin: 4
        spacing: 4

        BodyText {
            look: Theme.boldBody
            text: root.controller.warning.title
        }

        BulletList {
            look: Theme.boldBody
            color: Theme.ink
            texts: root.controller.warning.consequences
        }

        RowLayout {
            Layout.topMargin: 12
            visible: root.controller.lostTime !== ""
            spacing: 8

            Icon {
                Layout.alignment: Qt.AlignTop
                glyph: "error"
                color: Theme.hatYellow
            }

            BodyText {
                Layout.alignment: Qt.AlignTop
                text: root.controller.lostTime
            }
        }
    }

    BodyText {
        Layout.leftMargin: 4
        Layout.rightMargin: 4
        text: Tr.now.text("", "To delete your Mullvad VPN account, please enter your account number below.")
    }

    RowLayout {
        spacing: 12

        FilledField {
            label: Tr.now.text("", "Enter account number digits")
            value: root.controller.number
            problemText: root.controller.numberProblem
            secret: root.numberHidden
            readOnly: root.controller.isDeleting
            onEdited: value => root.controller.typeNumber(value)
        }

        IconButton {
            iconName: root.numberHidden ? "visibility" : "visibility-off"
            text: root.numberHidden ? Tr.now.text("accessibility", "Show account number")
                : Tr.now.text("accessibility", "Hide account number")
            onClicked: root.numberHidden = !root.numberHidden
        }
    }
}
