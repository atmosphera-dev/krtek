// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Dialogs
import Krtek.Ui

// Qt's own dialog for a file with server addresses. It opens right away.
FileDialog {
    required property OverridesController controller

    title: Tr.now.text("settings-import", "Import file")
    acceptLabel: Tr.now.text("", "Import")
    nameFilters: ["*.json"]
    onAccepted: controller.takeFile(selectedFile)
    Component.onCompleted: open()
}
