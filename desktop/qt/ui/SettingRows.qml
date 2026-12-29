// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// Rows with an outline, and what is said about them below.
ColumnLayout {
    id: root

    property string footer: ""
    default property alias rows: column.data

    Layout.fillWidth: true
    spacing: 4

    ColumnLayout {
        id: column

        spacing: 1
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
