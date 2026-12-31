// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// Issues on GitHub are public, so the app only shows the way there, and the logs to the user alone.
PageFrame {
    id: root

    required property ProblemReportController controller
    // The question about the version comes when the page is there and has the focus.
    property bool hasOpened: false

    function noteFocus() {
        hasOpened = hasOpened || activeFocus;
    }

    title: Tr.now.text("support-view", "Report a problem")
    onActiveFocusChanged: Qt.callLater(noteFocus)

    ColumnLayout {
        Layout.fillWidth: true
        Layout.topMargin: Theme.sectionGap
        spacing: Theme.groupGap

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: warning.implicitHeight + 2 * warning.anchors.margins
            radius: Theme.radius
            color: Theme.noticeTrack
            border.color: Theme.noticeEdge

            IconLine {
                id: warning

                anchors.fill: parent
                anchors.margins: 13
                anchors.leftMargin: 17
                anchors.rightMargin: 17
                glyph: "error"
                color: Theme.nosePink

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 4

                    Heading {
                        leftPadding: 0
                        text: Tr.now.text("support-view", "GitHub issues are public.")
                    }

                    UiText {
                        Layout.fillWidth: true
                        look: Theme.title
                        color: Theme.nosePink
                        text: Tr.now.text("support-view", "Never include your account number.")
                        wrapMode: Text.Wrap
                    }
                }
            }
        }

        ActionButton {
            kind: ActionButton.Main
            iconName: "icon-external"
            text: Tr.now.text("support-view", "Open Krtek's issues on GitHub")
            description: Tr.now.text("accessibility", "Opens externally")
            onClicked: root.controller.openIssues()
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.topMargin: Theme.groupGap
            Layout.bottomMargin: Theme.sectionGap
            implicitHeight: 1
            color: Theme.menuEdge
        }

        IconLine {
            Layout.leftMargin: 16
            Layout.rightMargin: 16
            glyph: "description"

            UiText {
                readonly property string message: Tr.now.text("support-view", "Don't post logs. They can contain server names and addresses.")

                Layout.fillWidth: true
                look: Theme.body
                color: Theme.value
                text: Tr.now.emphasized(Tr.now.boldLead(message))
                textFormat: Text.StyledText
                wrapMode: Text.Wrap
                Accessible.name: message
            }
        }

        ActionButton {
            iconName: "icon-external"
            text: Tr.now.text("support-view", "View app logs")
            description: Tr.now.text("accessibility", "Opens externally")
            enabled: root.controller.state.canViewLogs
            onClicked: root.controller.viewLogs()
        }
    }

    Dialog {
        shown: root.controller.warnsAboutVersion && root.hasOpened
        title: ""
        name: versionText.text
        iconName: "icon-alert-circle"
        iconColor: Theme.nosePink
        onCancelRequested: root.controller.ignoreVersion()

        Message {
            id: versionText

            text: Tr.now.text("support-view", "You are using an old version of the app. Try updating first to see if that fixes the problem.")
        }

        buttons: [
            ActionButton {
                kind: ActionButton.Main
                raised: true
                iconName: "icon-external"
                text: Tr.now.text("support-view", "Update app")
                description: Tr.now.text("accessibility", "Opens externally")
                enabled: root.controller.state.canUpdate
                onClicked: root.controller.openReleases()
            },
            ActionButton {
                kind: ActionButton.Destructive
                raised: true
                text: Tr.now.text("support-view", "Continue anyway")
                onClicked: root.controller.ignoreVersion()
            },
            ActionButton {
                raised: true
                text: Tr.now.text("", "Cancel")
                onClicked: root.controller.leave()
            }
        ]
    }

    // X-13: the old app says nothing when the logs can't be collected.
    Dialog {
        shown: root.controller.hasLogsProblem
        title: ""
        name: logsText.text
        iconName: "icon-alert-circle"
        iconColor: Theme.nosePink
        onCancelRequested: root.controller.closeLogsProblem()

        Message {
            id: logsText

            text: Tr.now.text("support-view", "Krtek couldn't collect the logs.")
        }

        buttons: ActionButton {
            raised: true
            text: Tr.now.text("", "Close")
            onClicked: root.controller.closeLogsProblem()
        }
    }

    // All that a dialog has to say, below its icon.
    component Message: DialogText {
        look: Theme.strongDialogText
        color: Theme.ink
        horizontalAlignment: Text.AlignHCenter
    }
}
