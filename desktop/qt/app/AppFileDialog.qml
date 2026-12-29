// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Dialogs
import Krtek.Ui

// Qt's own dialog for an app that is not in the list. It opens right away.
FileDialog {
    required property SplitTunnelingController controller

    title: Tr.now.text("split-tunneling-view", "Find another app")
    acceptLabel: Tr.now.text("split-tunneling-view", "Launch")
    onAccepted: controller.takeFile(selectedFile)
    onRejected: controller.cancelFileDialog()
    Component.onCompleted: open()
}
