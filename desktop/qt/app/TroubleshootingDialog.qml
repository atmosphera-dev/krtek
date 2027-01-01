// SPDX-License-Identifier: GPL-3.0-or-later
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

        BulletList {
            visible: root.steps.length > 0
            texts: root.steps
        }
    }

    DialogText {
        text: root.advice
    }

    buttons: ButtonPair {
        ActionButton {
            slim: true
            kind: ActionButton.Cancel
            raised: true
            text: Tr.now.text("", "Back")
            onClicked: root.cancelRequested()
        }

        ActionButton {
            slim: true
            kind: ActionButton.Main
            raised: true
            text: root.reportText
            onClicked: root.reportRequested()
        }
    }
}
