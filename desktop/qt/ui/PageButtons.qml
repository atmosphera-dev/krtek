// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// The end of a page: a line, and below it the button for the whole page.
ColumnLayout {
    id: root

    default property alias buttons: column.data

    Layout.fillWidth: true
    spacing: 12

    Rectangle {
        Layout.fillWidth: true
        implicitHeight: 1
        color: Theme.edge
    }

    ColumnLayout {
        id: column

        Layout.bottomMargin: 12
        spacing: 12
    }
}
