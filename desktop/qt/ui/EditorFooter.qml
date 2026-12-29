// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// The end of a page that changes something. An error is above the buttons, which stay where they are.
ColumnLayout {
    id: root

    property string errorText: ""
    // Everything that can be wrong, if the page knows it. Then there is always room for the longest of them.
    property list<string> errorTexts: []
    required property string cancelText
    required property string saveText
    property bool canSave: true
    // Saving takes something away for good.
    property bool destructive: false
    // See `ActionButton`.
    property bool slim: false

    signal cancelRequested
    signal saveRequested

    Layout.fillWidth: true
    spacing: 0

    Rectangle {
        Layout.fillWidth: true
        Layout.bottomMargin: 12
        implicitHeight: 1
        color: Theme.edge
    }

    Note {
        Layout.bottomMargin: 8
        visible: text !== "" && root.errorTexts.length === 0
        text: root.errorText
        color: Theme.nosePink
        Accessible.role: Accessible.AlertMessage
        Accessible.name: text
    }

    SteadyText {
        Layout.bottomMargin: 8
        visible: root.errorTexts.length > 0
        texts: root.errorTexts
        shown: root.errorTexts.indexOf(root.errorText)
        color: Theme.nosePink
        Accessible.role: Accessible.AlertMessage
        Accessible.name: spokenText
        Accessible.ignored: spokenText === ""
    }

    ButtonPair {
        Layout.bottomMargin: 12

        ActionButton {
            kind: ActionButton.Cancel
            slim: root.slim
            text: root.cancelText
            onClicked: root.cancelRequested()
        }

        ActionButton {
            kind: root.destructive ? ActionButton.Destructive : ActionButton.Main
            slim: root.slim
            text: root.saveText
            enabled: root.canSave
            onClicked: root.saveRequested()
        }
    }
}
