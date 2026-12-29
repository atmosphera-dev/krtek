// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// The one place for notices. The space is always there, so nothing moves when a notice comes or goes.
Item {
    id: root

    required property FrameController frame
    readonly property var notice: frame.notice

    readonly property color signColor: [Theme.nosePink, Theme.grassGreen, Theme.hatYellow, Theme.nosePink][notice.sign]
    readonly property bool isAlarming: notice.sign === Words.Block || notice.sign === Words.Bad

    objectName: "notice-slot"
    clip: true

    Announcer {
        text: root.notice.shape === Words.Plain ? note.spokenText
            : root.notice.title === "" ? "" : root.notice.title + ". " + box.spokenText
    }

    NoticeBox {
        objectName: "notice"
        id: box

        anchors.left: parent.left
        anchors.right: parent.right
        y: Theme.notePadding + 4
        visible: root.notice.shape === Words.Box
        title: root.notice.title
        titleLines: root.notice.titleLines
        text: root.notice.text
        marked: root.notice.marked
        textLines: root.notice.textLines
        linkName: root.notice.linkName
        dotted: root.notice.sign !== Words.Block
        iconColor: root.signColor
        border.color: root.isAlarming ? Theme.noticeEdge : Theme.edge
        actionText: root.notice.actionText
        actionEnabled: root.notice.actionEnabled
        inProgress: root.notice.inProgress
        onActionRequested: root.frame.doNoticeAction()
        onLinkActivated: root.frame.openNoticeLink()

        NoticeSideButton {
            notice: root.notice
            onClicked: root.frame.doNoticeSideAction()
        }
    }

    ColumnLayout {
        anchors.left: parent.left
        anchors.right: parent.right
        y: Theme.notePadding
        visible: root.notice.shape === Words.Plain
        spacing: 4

        MarkedText {
            id: note

            Layout.fillWidth: true
            objectName: "note"
            color: Theme.value
            text: root.notice.text
            textFormat: root.notice.marked ? Text.StyledText : Text.PlainText
            linkName: root.notice.linkName
            elide: Text.ElideRight
            maximumLineCount: root.notice.textLines
            horizontalAlignment: Text.AlignHCenter
            onLinkActivated: root.frame.openNoticeLink()
        }

        RowLayout {
            Layout.alignment: Qt.AlignHCenter
            spacing: 16

            NoticeSideButton {
                notice: root.notice
                onClicked: root.frame.doNoticeSideAction()
            }

            TextButton {
                visible: text !== ""
                enabled: root.notice.actionEnabled
                text: root.notice.actionText
                onClicked: root.frame.doNoticeAction()
            }
        }
    }
}
