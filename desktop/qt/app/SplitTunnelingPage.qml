// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property SplitTunnelingController controller

    title: controller.state.title
    locked: controller.isChoosing
    // Back from the file dialog.
    onLockedChanged: {
        if (!locked)
            findButton.forceActiveFocus(Qt.OtherFocusReason);
    }
    announcement: notFound.visible ? notFound.spokenText : ""

    // The one that is not shown keeps its room, so nothing moves.
    Item {
        Layout.fillWidth: true
        implicitHeight: childrenRect.height

        Note {
            width: parent.width
            text: Tr.now.text("split-tunneling-view", "Click on an app to launch it. Its traffic will bypass the VPN tunnel until you close it.")
            opacity: root.controller.state.isSupported ? 1 : 0
            Accessible.ignored: !root.controller.state.isSupported
        }

        RowLayout {
            width: parent.width
            spacing: 8
            enabled: !root.controller.state.isSupported
            opacity: enabled ? 1 : 0

            Icon {
                glyph: "icon-info-circle"
                size: 18
                color: Theme.value
            }

            // The link goes into the next line if it doesn't fit behind the text.
            Flow {
                Layout.fillWidth: true

                Note {
                    width: Math.min(implicitWidth, parent.width)
                    rightPadding: 4
                    text: root.controller.state.unsupportedText
                    Accessible.ignored: root.controller.state.isSupported
                }

                TextLink {
                    text: Tr.now.text("split-tunneling-view", "Click here to learn more")
                    description: root.controller.state.unsupportedText
                    onClicked: root.controller.explainSupport()
                    Accessible.ignored: root.controller.state.isSupported
                }
            }
        }
    }

    SearchField {
        label: placeholderText
        placeholderText: Tr.now.text("", "Search for...")
        clearText: Tr.now.text("", "Clear")
        isPale: true
        enabled: root.controller.state.isSupported
        onSearched: text => root.controller.search(text)
    }

    ColumnLayout {
        visible: notFound.text !== ""
        spacing: 0

        MarkedText {
            id: notFound

            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            look: Theme.strongText
            color: Theme.value
            text: root.controller.state.notFound
            horizontalAlignment: Text.AlignHCenter
        }

        Note {
            look: Theme.strongText
            Layout.bottomMargin: 8
            text: Tr.now.text("", "Try a different search.")
            horizontalAlignment: Text.AlignHCenter
        }
    }

    Group {
        visible: list.count > 0

        Repeater {
            id: list

            model: root.controller.apps

            AppRow {
                id: row

                onClicked: root.controller.press(row.key)
            }
        }
    }

    Spinner {
        Layout.alignment: Qt.AlignHCenter
        Layout.topMargin: 24
        visible: root.controller.state.isReading
        size: 48
    }

    ActionButton {
        id: findButton

        text: Tr.now.text("split-tunneling-view", "Find another app")
        enabled: root.controller.state.isSupported
        onClicked: root.controller.chooseFile()
    }

    InfoDialog {
        shown: root.controller.showsDialog && root.controller.dialog.isInformation
        subject: "fork-right"
        texts: [root.controller.dialog.text]
        closeText: root.controller.dialog.closeText
        onCancelRequested: root.controller.closeDialog()
    }

    Dialog {
        shown: root.controller.showsDialog && !root.controller.dialog.isInformation
        title: ""
        name: root.controller.dialog.text
        iconName: root.controller.dialog.iconName
        iconColor: root.controller.dialog.isProblem ? Theme.nosePink
            : root.controller.dialog.offersStart ? Theme.hatYellow
            : Theme.ink
        onCancelRequested: root.controller.closeDialog()

        DialogText {
            text: root.controller.dialog.text
        }

        buttons: RowLayout {
            spacing: 12
            uniformCellSizes: true

            ActionButton {
                kind: startButton.visible ? ActionButton.Cancel : ActionButton.Secondary
                raised: true
                text: root.controller.dialog.closeText
                onClicked: root.controller.closeDialog()
            }

            ActionButton {
                id: startButton

                visible: root.controller.dialog.offersStart
                kind: ActionButton.Main
                raised: true
                text: Tr.now.text("split-tunneling-view", "Launch")
                onClicked: root.controller.startAnyway()
            }
        }
    }

    Loader {
        id: fileDialog

        objectName: "own-file-dialog"
        // It is a window of its own, and takes no place here.
        visible: false
    }

    Connections {
        target: root.controller

        function onFileDialogNeeded() {
            fileDialog.setSource("AppFileDialog.qml", { controller: root.controller, parentWindow: root.Window.window });
        }
    }
}
