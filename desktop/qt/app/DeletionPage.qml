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
        errorTexts: root.controller.problems
        destructive: true
        onCancelRequested: root.controller.cancel()
        onSaveRequested: root.controller.deleteAccount()
    }

    ColumnLayout {
        Layout.fillWidth: true
        Layout.minimumHeight: Theme.compact ? 288 : 306
        spacing: 0

        WarningCard {
            title: root.controller.warning.title

            BulletList {
                look: Theme.compact ? Theme.text : Theme.body
                color: Theme.ink
                pointColor: Theme.nosePink
                texts: root.controller.warning.consequences
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 1
                color: Theme.edge
                opacity: root.controller.lostTime === "" ? 0 : 1
            }

            IconLine {
                glyph: "account-circle"
                centered: true
                opacity: root.controller.lostTime === "" ? 0 : 1

                BodyText {
                    look: Theme.compact ? Theme.strongText : Theme.title
                    text: root.controller.lostTime
                    Accessible.ignored: text === ""
                }
            }
        }

        BodyText {
            Layout.topMargin: Theme.compact ? 8 : 12
            text: Tr.now.text("", "To delete your Mullvad VPN account, please enter your account number below.")
        }

        Item {
            Layout.fillHeight: true
            Layout.minimumHeight: Theme.compact ? 8 : 12
        }

        RowLayout {
            Layout.fillHeight: false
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
}
