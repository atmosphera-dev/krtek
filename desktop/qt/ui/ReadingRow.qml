// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A list item in a Group, with a decorative subject icon.
ColumnLayout {
    id: root

    required property string glyph
    required property string text
    property int textRole: Accessible.ListItem

    Layout.fillWidth: true
    Layout.minimumHeight: Theme.compact ? 0 : Theme.rowHeight
    spacing: 0

    Rectangle {
        Layout.fillWidth: true
        implicitHeight: 1
        visible: !root.RowPlace.first
        color: Theme.edge
    }

    IconLine {
        Layout.leftMargin: Theme.compact ? 10 : 16
        Layout.rightMargin: Layout.leftMargin
        Layout.topMargin: Theme.compact ? 6 : 12
        Layout.bottomMargin: Layout.topMargin
        centered: true
        glyph: root.glyph
        columnSpacing: Theme.compact ? 8 : 10

        UiText {
            Layout.fillWidth: true
            look: Theme.compact ? Theme.text : Theme.body
            text: root.text
            wrapMode: Text.Wrap
            Accessible.role: root.textRole
        }
    }
}
