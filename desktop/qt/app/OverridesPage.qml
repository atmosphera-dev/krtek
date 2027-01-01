// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property OverridesController controller

    title: Tr.now.text("settings-import", "Server IP override")
    announcement: controller.state.hasResult ? controller.state.title + ", " + controller.state.help : ""

    actions: InfoButton {
        color: Theme.value
        hoverColor: Theme.ink
        heading: root.title
        subject: "storage"
        texts: [
            Tr.now.text("settings-import", "On some networks, where various types of censorship are being used, Mullvad's server IP addresses are sometimes blocked."),
            Tr.now.text("settings-import", "To circumvent this you can import a file or a text, provided by Mullvad's support team, with new IP addresses that override the default addresses of the servers in the Select location view."),
            Tr.now.text("settings-import", "If you are having issues connecting to VPN servers, please contact Mullvad's support.")
        ]
    }

    Note {
        text: Tr.now.text("settings-import", "Import files or text with new IP addresses for the servers in the Select location view.")
    }

    ActionButton {
        text: Tr.now.text("settings-import", "Import via text")
        onClicked: root.controller.openText()
    }

    ActionButton {
        text: Tr.now.text("settings-import", "Import file")
        onClicked: root.controller.chooseFile()
    }

    Rectangle {
        id: result

        readonly property bool failed: root.controller.state.failed

        Layout.fillWidth: true
        implicitHeight: line.implicitHeight + 2 * line.anchors.margins
        radius: Theme.radius
        color: failed ? Theme.noticeTrack : Theme.panel
        border.color: failed ? Theme.noticeEdge : Theme.edge
        Accessible.role: Accessible.StaticText
        Accessible.name: status.text
        Accessible.description: help.text

        IconLine {
            id: line

            anchors.fill: parent
            anchors.margins: 17
            centered: true
            columnSpacing: 12
            iconSize: 24
            glyph: root.controller.state.iconName
            color: result.failed ? Theme.nosePink : Theme.hatYellow

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4

                InkNote {
                    id: status

                    look: Theme.outcome
                    color: result.failed ? Theme.nosePink : Theme.ink
                    text: root.controller.state.title
                    Accessible.ignored: true
                }

                InkNote {
                    id: help

                    visible: text !== ""
                    text: root.controller.state.help
                    Accessible.ignored: true
                }
            }
        }
    }

    footer: PageButtons {
        ActionButton {
            kind: ActionButton.Destructive
            text: Tr.now.text("settings-import", "Clear all overrides")
            enabled: root.controller.state.canClear
            onClicked: root.controller.askToClear()
        }
    }

    ConfirmDialog {
        shown: root.controller.asksToClear
        title: Tr.now.text("settings-import", "Clear all overrides?")
        iconName: "icon-alert-circle"
        iconColor: Theme.nosePink
        text: Tr.now.text("settings-import", "Clearing the imported overrides changes the server IPs, in the Select location view, back to default.")
        cancelText: Tr.now.text("", "Cancel")
        confirmText: Tr.now.text("", "Clear")
        destructive: true
        onCancelRequested: root.controller.keep()
        onConfirmed: root.controller.clear()
    }

    // Only for a desktop without a portal for files.
    Loader {
        id: fileDialog

        objectName: "own-file-dialog"
    }

    Connections {
        target: root.controller

        function onFileDialogNeeded() {
            fileDialog.setSource("OverridesFileDialog.qml", { controller: root.controller, parentWindow: root.Window.window });
        }
    }
}
