// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// What is wrong, what the user can try, and the way to a problem report.
Dialog {
    id: root

    required property string details
    required property list<string> steps
    required property string advice
    required property string reportText
    property int stepsGap: 12

    signal reportRequested

    title: ""
    name: details
    iconName: "icon-info-circle"

    ColumnLayout {
        Layout.fillWidth: true
        spacing: root.stepsGap

        DialogText {
            text: root.details
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: root.steps.length > 0
            spacing: 0
            Accessible.role: Accessible.List

            Repeater {
                model: root.steps

                RowLayout {
                    id: step

                    required property string modelData

                    spacing: 0

                    // The point of the list, on the first line of the text.
                    Item {
                        Layout.preferredWidth: 20
                        Layout.preferredHeight: Theme.dialogText.lineHeight
                        Layout.alignment: Qt.AlignTop

                        Rectangle {
                            anchors.verticalCenter: parent.verticalCenter
                            x: 4
                            width: 5
                            height: 5
                            radius: 2.5
                            color: Theme.value
                        }
                    }

                    DialogText {
                        text: step.modelData
                        Accessible.role: Accessible.ListItem
                    }
                }
            }
        }
    }

    DialogText {
        text: root.advice
    }

    buttons: ButtonPair {
        ActionButton {
            kind: ActionButton.Cancel
            raised: true
            text: Tr.now.text("", "Back")
            onClicked: root.cancelRequested()
        }

        ActionButton {
            kind: ActionButton.Main
            raised: true
            text: root.reportText
            onClicked: root.reportRequested()
        }
    }
}
