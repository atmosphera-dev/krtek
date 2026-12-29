// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property SetupFinishedController controller

    title: Tr.now.text("connect-view", "You’re all set!")

    ColumnLayout {
        Layout.fillWidth: true
        Layout.minimumHeight: root.bodyHeight
        spacing: Theme.groupGap

        ColumnLayout {
            Layout.fillWidth: true
            Layout.topMargin: 4
            spacing: 8

            Note {
                text: Tr.now.text("connect-view", "Go ahead and start using the app to begin reclaiming your online privacy.")
                Accessible.role: Accessible.StaticText
                Accessible.name: text
            }

            Note {
                text: Tr.now.text("connect-view", "To continue your journey as a privacy ninja, visit our website to pick up other privacy-friendly habits and tools.")
                Accessible.role: Accessible.StaticText
                Accessible.name: text
            }
        }

        Item {
            Layout.fillHeight: true
        }

        ActionButton {
            slim: true
            iconName: "icon-external"
            text: Tr.now.text("connect-view", "Learn about privacy")
            description: Tr.now.text("accessibility", "Opens externally")
            onClicked: root.controller.openPrivacyGuide()
        }

        ActionButton {
            slim: true
            kind: ActionButton.Main
            text: Tr.now.text("connect-view", "Start using the app")
            onClicked: root.controller.start()
        }
    }
}
