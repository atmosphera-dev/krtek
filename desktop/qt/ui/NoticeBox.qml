// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// What the user should know, with one thing to do about it. It is cut to its lines, so that it fits into
// its slot.
Rectangle {
    id: root

    required property string title
    property int titleLines: 1
    // From `Tr.now.styled` when there is a link in it.
    property string text: ""
    property bool marked: false
    property int textLines: 4
    // For screen readers, instead of the text of the link.
    property string linkName: ""
    readonly property string spokenText: message.spokenText
    property string iconName: "block"
    property color iconColor: Theme.nosePink
    // A dot instead of the icon.
    property bool dotted: false
    property string actionText: ""
    property bool actionEnabled: true
    property bool inProgress: false
    // Next to the text, for actions that are an icon.
    default property alias sideActions: side.data

    signal actionRequested
    signal linkActivated(link: string)

    Layout.fillWidth: true
    implicitWidth: content.implicitWidth + 2
    implicitHeight: content.implicitHeight + 2 + (inProgress ? bar.height : 0)
    radius: Theme.radius
    color: Theme.panel
    border.color: Theme.noticeEdge
    Accessible.role: Accessible.Notification
    Accessible.name: title
    Accessible.description: spokenText

    ColumnLayout {
        id: content

        anchors.fill: parent
        anchors.margins: 1
        anchors.bottomMargin: 1 + (root.inProgress ? bar.height : 0)
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.leftMargin: 13
            Layout.rightMargin: 12
            Layout.topMargin: 11
            Layout.bottomMargin: 11
            spacing: 10

            Icon {
                Layout.alignment: Qt.AlignTop
                visible: Theme.noticeIcon && !root.dotted
                glyph: root.iconName
                size: 20
                color: root.iconColor
            }

            Dot {
                Layout.alignment: Qt.AlignTop
                Layout.margins: 5
                visible: Theme.noticeIcon && root.dotted
                implicitWidth: 10
                implicitHeight: 10
                radius: 5
                color: root.iconColor
            }

            ColumnLayout {
                Layout.fillWidth: true
                Layout.alignment: Qt.AlignTop
                spacing: 0

                LineText {
                    Layout.fillWidth: true
                    look: Theme.noticeTitle
                    text: root.title
                    wrapMode: Text.Wrap
                    maximumLineCount: root.titleLines
                    Accessible.ignored: true
                }

                MarkedText {
                    id: message

                    Layout.fillWidth: true
                    visible: text !== ""
                    look: Theme.noticeText
                    color: Theme.value
                    text: root.text
                    textFormat: root.marked ? Text.StyledText : Text.PlainText
                    elide: Text.ElideRight
                    maximumLineCount: root.textLines
                    linkName: root.linkName
                    onLinkActivated: link => root.linkActivated(link)
                }

                TextButton {
                    Layout.topMargin: 8
                    Layout.maximumWidth: parent.width
                    visible: text !== ""
                    enabled: root.actionEnabled
                    text: root.actionText
                    onClicked: root.actionRequested()
                }
            }

            RowLayout {
                id: side

                Layout.alignment: Qt.AlignVCenter
                visible: children.length > 0
            }
        }
    }

    BusyBar {
        id: bar

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.margins: 1
        corner: root.radius - 1
        visible: root.inProgress
        Accessible.role: Accessible.ProgressBar
        Accessible.name: root.title
    }
}
