// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property ManageDevicesController controller

    title: Tr.now.text("device-management", "Manage devices")

    Note {
        text: Tr.now.text("device-management", "View and manage all your logged in devices. You can have up to 5 devices on one account at a time. Each device gets a name when logged in to help you tell them apart easily.")
        Accessible.role: Accessible.StaticText
        Accessible.name: text
    }

    DeviceRows {
        devices: root.controller.devices
    }

    ColumnLayout {
        Layout.fillWidth: true
        Layout.leftMargin: 16
        Layout.rightMargin: 16
        visible: root.controller.hasFailed || root.controller.isLoading
        spacing: 16

        Item {
            Layout.fillWidth: true
            implicitHeight: 48

            Icon {
                anchors.centerIn: parent
                visible: !root.controller.isReading
                glyph: "negative"
                size: 48
            }

            Spinner {
                anchors.centerIn: parent
                visible: root.controller.isReading
                size: 48
            }
        }

        UiText {
            Layout.alignment: Qt.AlignHCenter
            visible: root.controller.hasFailed
            look: Theme.title
            text: Tr.now.text("", "Failed to fetch list of devices")
            Accessible.role: Accessible.AlertMessage
            Accessible.name: text
        }

        ActionButton {
            slim: true
            visible: root.controller.hasFailed
            enabled: !root.controller.isReading
            text: Tr.now.text("device-management", "Try again")
            onClicked: root.controller.read()
        }
    }
}
