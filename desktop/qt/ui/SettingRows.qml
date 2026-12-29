// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// Rows with an outline, and what is said about them below.
ColumnLayout {
    id: root

    property string footer: ""
    // Between the rows. With -1 they share the line between them.
    property int gap: 1
    default property alias rows: column.data

    Layout.fillWidth: true
    spacing: 4

    ColumnLayout {
        id: column

        spacing: root.gap
    }

    Note {
        Layout.leftMargin: 16
        Layout.rightMargin: 16
        visible: text !== ""
        text: root.footer
        Accessible.role: Accessible.StaticText
        Accessible.name: text
    }

    RowPlaces {
        container: column
        outlined: true
    }
}
