// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// Rows of a form that belong together. They share the line between them.
ColumnLayout {
    id: root

    property string title: ""
    // What the button next to the title explains.
    property list<string> help: []
    property string helpIcon: "info"
    default property alias rows: column.data

    Layout.fillWidth: true
    // More than between other groups.
    Layout.bottomMargin: 8
    spacing: 8

    RowLayout {
        Layout.leftMargin: 16
        spacing: 8
        visible: root.title !== ""

        UiText {
            look: Theme.strongText
            text: root.title
            color: Theme.value
            Accessible.role: Accessible.Heading
            Accessible.name: text
        }

        InfoButton {
            Layout.alignment: Qt.AlignTop
            visible: root.help.length > 0
            iconSize: 18
            description: root.title
            subject: root.helpIcon
            texts: root.help
        }
    }

    ColumnLayout {
        id: column

        spacing: -1
    }

    RowPlaces {
        container: column
        outlined: true
    }
}
