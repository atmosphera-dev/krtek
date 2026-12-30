// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A warning on its own, or the lead of a card explaining its consequences.
Rectangle {
    id: root

    required property string title
    default property alias details: details.data
    readonly property bool expanded: details.children.length > 0
    readonly property int inset: Theme.compact ? (expanded ? 12 : 10) : 16

    Layout.fillWidth: true
    implicitHeight: content.implicitHeight + content.anchors.topMargin + content.anchors.bottomMargin
    color: expanded ? Theme.panel : Theme.noticeTrack
    border.color: expanded ? Theme.edge : Theme.noticeEdge
    radius: Theme.radius

    ColumnLayout {
        id: content

        anchors.fill: parent
        anchors.leftMargin: root.inset + 1
        anchors.rightMargin: anchors.leftMargin
        anchors.topMargin: Theme.compact ? 9 : 13
        anchors.bottomMargin: anchors.topMargin
        spacing: Theme.compact ? 6 : 8

        IconLine {
            centered: true
            glyph: "error"
            color: Theme.nosePink
            columnSpacing: Theme.compact && !root.expanded ? 8 : 10

            UiText {
                Layout.fillWidth: true
                look: Theme.compact && !root.expanded ? Theme.strongText : Theme.title
                color: Theme.nosePink
                text: root.title
                wrapMode: Text.Wrap
            }
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1
            color: Theme.edge
            visible: root.expanded
        }

        ColumnLayout {
            id: details

            Layout.fillWidth: true
            visible: root.expanded
            spacing: content.spacing
        }
    }
}
