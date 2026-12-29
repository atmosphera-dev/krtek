// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Dialogs
import Krtek.Ui

// Qt's own dialog for the file of a tunnel. It opens right away.
FileDialog {
    required property WireGuardController controller

    title: Tr.now.text("wireguard-tunnel-feature", "Choose .conf or .vpn file")
    onAccepted: controller.takeFile(selectedFile)
    onRejected: controller.cancelFileDialog()
    Component.onCompleted: open()
}
