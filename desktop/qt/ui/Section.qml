// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// What belongs together on a page, under its heading.
ColumnLayout {
    id: root

    property string title: ""
    default property alias parts: column.data

    Layout.fillWidth: true
    spacing: Theme.sectionGap

    Heading {
        visible: text !== ""
        text: root.title
    }

    ColumnLayout {
        id: column

        Layout.fillWidth: true
        spacing: Theme.sectionGap
    }
}
