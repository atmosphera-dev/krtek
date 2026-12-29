// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// The tunnel, or the ways to add one.
EditorPage {
    id: root

    required property WireGuardController controller
    readonly property WireGuardStep step: content.item as WireGuardStep

    function save() {
        step.save();
    }

    editor: controller
    title: controller.title
    hasFooter: saveText !== ""
    saveText: step?.saveText ?? ""
    initialFocus: step?.firstField ?? null

    Loader {
        id: content

        Layout.fillWidth: true
        sourceComponent: root.controller.step === Networks.WireGuardStep.Tunnel ? tunnel
            : root.controller.step === Networks.WireGuardStep.Choices ? choices
            : root.controller.step === Networks.WireGuardStep.Unavailable ? unavailable
            : root.controller.step === Networks.WireGuardStep.Paste ? paste
            : root.controller.step === Networks.WireGuardStep.File ? file
            : root.controller.step === Networks.WireGuardStep.Manual ? manual
            : root.controller.step === Networks.WireGuardStep.Review ? review
            : null
        // A step opens like a page.
        onLoaded: {
            if (root.activeFocus) {
                root.contentY = 0;
                root.takeFocus();
            }
        }
    }

    Component { id: tunnel; TunnelDetails { controller: root.controller } }
    Component { id: choices; ImportChoices { controller: root.controller } }
    Component { id: paste; PasteImport { controller: root.controller } }
    Component { id: file; FileImport { controller: root.controller } }
    Component { id: manual; ManualImport { controller: root.controller } }
    Component { id: review; ImportReview { controller: root.controller } }

    Component {
        id: unavailable

        WireGuardStep {
            Note {
                text: root.controller.note
                color: Theme.nosePink
            }
        }
    }

    // It stays open to say why the tunnel could not be deleted.
    ConfirmDialog {
        shown: root.controller.asksToDelete
        title: Tr.now.text("wireguard-tunnel-feature", "Delete WireGuard tunnel?")
        text: Tr.now.text("wireguard-tunnel-feature", "This removes the WireGuard tunnel configuration and its keys.")
        errorText: root.controller.deletionError
        cancelText: Tr.now.text("", "Cancel")
        confirmText: Tr.now.text("wireguard-tunnel-feature", "Delete")
        destructive: true
        onCancelRequested: root.controller.cancelDeletion()
        onConfirmed: root.controller.confirmDeletion()
    }

    // Only for a desktop without a portal for files.
    Loader {
        id: fileDialog

        objectName: "own-file-dialog"
        // It is a window of its own, and takes no place here.
        visible: false
    }

    Connections {
        target: root.controller

        function onFileDialogNeeded() {
            fileDialog.setSource("OwnFileDialog.qml", { controller: root.controller, parentWindow: root.Window.window });
        }
    }
}
