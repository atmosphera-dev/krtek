// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property AccountDeletedController controller

    title: Tr.now.text("", "Account deleted")

    ColumnLayout {
        Layout.fillWidth: true
        Layout.minimumHeight: root.bodyHeight
        spacing: Theme.groupGap

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 16

            Item {
                Layout.fillHeight: true
            }

            Icon {
                Layout.alignment: Qt.AlignHCenter
                glyph: "positive"
                size: 48
            }

            Note {
                text: root.controller.text
                horizontalAlignment: Text.AlignHCenter
                Accessible.role: Accessible.StaticText
                Accessible.name: text
            }

            Item {
                Layout.fillHeight: true
            }
        }

        ActionButton {
            kind: ActionButton.Main
            text: Tr.now.text("device-management", "Go to login")
            onClicked: root.controller.openLogin()
        }
    }
}
