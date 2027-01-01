// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

PageFrame {
    id: root

    required property TooManyDevicesController controller

    title: controller.hasRoom ? Tr.now.text("device-management", "Super!")
        : Tr.now.text("device-management", "Too many devices")
    announcement: title
    footer: EditorFooter {
        slim: true
        cancelText: Tr.now.text("", "Back")
        saveText: Tr.now.text("device-management", "Continue with login")
        canSave: root.controller.hasRoom
        onCancelRequested: root.controller.cancel()
        onSaveRequested: root.controller.logIn()
    }

    SteadyText {
        shown: root.controller.hasRoom ? 1 : 0
        texts: [
            Tr.now.text("device-management", "Please log out of at least one by removing it from the list below. You can find the corresponding device name under the device’s Account settings."),
            Tr.now.text("device-management", "You can now continue logging in on this device.")
        ]
    }

    DeviceRows {
        devices: root.controller.devices
    }
}
