// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// Center the result in the space above the action. Long translations scroll with it.
PageFrame {
    id: root

    property string heading: ""
    required property string message
    required property string action

    signal continued

    ColumnLayout {
        Layout.fillWidth: true
        Layout.minimumHeight: root.bodyHeight
        spacing: Theme.groupGap

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true
            implicitHeight: result.implicitHeight

            ColumnLayout {
                id: result

                anchors.centerIn: parent
                width: parent.width
                spacing: Theme.groupGap

                Icon {
                    Layout.alignment: Qt.AlignHCenter
                    glyph: "positive"
                    size: receipt.visible ? 48 : 60
                    Accessible.ignored: true
                }

                Heading {
                    id: receipt

                    // Use shorter lines for a wrapping receipt, keeping the date together.
                    Layout.maximumWidth: implicitWidth > 388 ? 260 : 388
                    Layout.alignment: Qt.AlignHCenter
                    leftPadding: 0
                    visible: text !== ""
                    look: Theme.pageTitle
                    text: root.heading
                    horizontalAlignment: Text.AlignHCenter
                }

                UiText {
                    Layout.fillWidth: true
                    Layout.maximumWidth: !receipt.visible ? 320 : implicitWidth > 310 ? 260 : 310
                    Layout.alignment: Qt.AlignHCenter
                    look: receipt.visible ? Theme.body : Theme.heading
                    text: root.message
                    wrapMode: Text.Wrap
                    horizontalAlignment: Text.AlignHCenter
                }
            }
        }

        ActionButton {
            slim: true
            kind: ActionButton.Main
            text: root.action
            onClicked: root.continued()
        }
    }
}
