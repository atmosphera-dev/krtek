// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A card of rows with a line between them, under its title.
ColumnLayout {
    id: root

    property string title: ""
    default property alias rows: column.data

    Layout.fillWidth: true
    spacing: Theme.sectionGap
    Accessible.role: Accessible.Grouping
    Accessible.name: title
    // Without a title it would only be read as "panel".
    Accessible.ignored: title === ""

    Heading {
        visible: text !== ""
        text: root.title
    }

    Rectangle {
        Layout.fillWidth: true
        implicitWidth: column.implicitWidth + 2
        implicitHeight: column.implicitHeight + 2
        radius: Theme.radius
        color: Theme.panel
        border.color: Theme.edge

        ColumnLayout {
            id: column

            anchors.fill: parent
            anchors.margins: 1
            spacing: 0
        }

        RowPlaces {
            container: column
        }
    }
}
