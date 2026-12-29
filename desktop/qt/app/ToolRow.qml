// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// Something that a tool has found, with lines of text under its title.
Item {
    id: root

    required property string title
    property string iconName: ""
    property color iconColor: Theme.hatYellow
    // Nothing is above it in its card.
    property bool first: false
    default property alias lines: texts.data

    readonly property int lineHeight: first ? 0 : 1

    Layout.fillWidth: true
    implicitHeight: Math.max(Theme.rowHeight, texts.implicitHeight + lineHeight + 12)

    Rectangle {
        width: parent.width
        height: 1
        visible: !root.first
        color: Theme.edge
    }

    RowLayout {
        anchors.fill: parent
        anchors.topMargin: root.lineHeight
        anchors.leftMargin: 16
        anchors.rightMargin: 8
        spacing: 10

        Icon {
            visible: root.iconName !== ""
            glyph: visible ? root.iconName : "add"
            color: root.iconColor
        }

        ColumnLayout {
            id: texts

            Layout.fillWidth: true
            spacing: 0

            UiText {
                Layout.fillWidth: true
                look: Theme.boldTitle
                text: root.title
                wrapMode: Text.Wrap
            }
        }
    }
}
