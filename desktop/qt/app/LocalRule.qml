// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// One rule in the list, with what it does right now.
ColumnLayout {
    id: root

    required property string key
    required property string name
    required property string ranges
    required property string network
    required property string status
    required property bool canEdit
    property bool canChange: true

    signal editRequested
    signal deleteRequested

    Layout.fillWidth: true
    spacing: 4
    Accessible.role: Accessible.ListItem
    Accessible.name: name

    Rectangle {
        Layout.fillWidth: true
        Layout.bottomMargin: 8
        implicitHeight: 1
        color: Theme.edge
    }

    PlainHeading {
        text: root.name
    }

    // A stored rule can be without any, and then there is no empty line.
    InkNote {
        Layout.preferredHeight: text !== "" ? implicitHeight : 0
        text: root.ranges
    }

    InkNote {
        text: root.network
    }

    // It changes with the network, so it always takes one line.
    LineText {
        Layout.fillWidth: true
        text: root.status
    }

    RowLayout {
        Layout.bottomMargin: 4
        spacing: 16

        TextAction {
            leftPadding: 0
            text: Tr.now.text("local-network-rules-feature", "Edit")
            description: root.name
            enabled: root.canChange && root.canEdit
            onClicked: root.editRequested()
        }

        TextAction {
            leftPadding: 0
            text: Tr.now.text("local-network-rules-feature", "Delete")
            description: root.name
            enabled: root.canChange
            onClicked: root.deleteRequested()
        }
    }
}
