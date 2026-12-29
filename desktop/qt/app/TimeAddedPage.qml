// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property TimeAddedController controller

    title: Tr.now.text("", "Add time")

    ColumnLayout {
        Layout.fillWidth: true
        Layout.minimumHeight: root.bodyHeight
        spacing: 8

        Heading {
            Layout.topMargin: 4
            leftPadding: 0
            text: root.controller.heading
        }

        Note {
            text: root.controller.text
            Accessible.role: Accessible.StaticText
            Accessible.name: text
        }

        Item {
            Layout.fillHeight: true
        }

        ActionButton {
            slim: true
            kind: ActionButton.Main
            text: Tr.now.text("", "Next")
            onClicked: root.controller.goOn()
        }
    }
}
