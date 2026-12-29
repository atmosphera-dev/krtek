// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property ProblemReportController controller
    readonly property bool reviewing: controller.state.isReviewing
    // The question about the version comes when the page is there and has the focus.
    property bool hasOpened: false

    function noteFocus() {
        hasOpened = hasOpened || activeFocus;
    }

    title: Tr.now.text("support-view", "Report a problem")
    onActiveFocusChanged: Qt.callLater(noteFocus)
    // A step opens like a page.
    onReviewingChanged: focusTitle()

    ColumnLayout {
        Layout.fillWidth: true
        Layout.minimumHeight: root.bodyHeight
        spacing: Theme.groupGap

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: false
            spacing: 8

            ReportNote {
                text: Tr.now.text("support-view", "Krtek support uses public GitHub issues. Opening the link shares the reviewed text with your browser and GitHub. Never include your account number.")
            }

            ReportNote {
                visible: !root.reviewing
                text: Tr.now.text("support-view", "No logs or account data are attached automatically. Review logs before you choose to share them.")
            }

            ReportNote {
                visible: root.reviewing && root.controller.state.hasToBePasted
                text: Tr.now.text("support-view", "Copy the complete text, open GitHub, then paste it into a new issue.")
            }
        }

        TextArea {
            Layout.preferredHeight: 70
            Layout.minimumHeight: 70
            visible: !root.reviewing
            look: Theme.text
            label: placeholderText
            placeholderText: Tr.now.text("support-view", "What happened?")
            value: root.controller.message
            onEdited: value => root.controller.write(value)
        }

        TextArea {
            Layout.preferredHeight: 70
            Layout.minimumHeight: 70
            visible: root.reviewing
            look: Theme.text
            readOnly: true
            label: root.title
            value: root.controller.state.issueText
        }

        ActionButton {
            visible: !root.reviewing
            iconName: "icon-external"
            text: Tr.now.text("support-view", "View app logs")
            description: Tr.now.text("accessibility", "Opens externally")
            enabled: root.controller.state.canViewLogs
            onClicked: root.controller.viewLogs()
        }

        ActionButton {
            visible: !root.reviewing
            kind: ActionButton.Main
            text: Tr.now.text("support-view", "Review issue")
            enabled: root.controller.state.canReview
            onClicked: root.controller.review()
        }

        ActionButton {
            visible: root.reviewing
            text: Tr.now.text("support-view", "Edit message")
            onClicked: root.controller.edit()
        }

        ActionButton {
            visible: root.reviewing
            text: Tr.now.text("support-view", "Copy issue text")
            onClicked: root.controller.copyIssue()
        }

        ActionButton {
            visible: root.reviewing
            kind: ActionButton.Main
            iconName: "icon-external"
            text: Tr.now.text("support-view", "Open GitHub issue")
            description: Tr.now.text("accessibility", "Opens externally")
            onClicked: root.controller.openIssue()
        }
    }

    Dialog {
        shown: root.controller.warnsAboutVersion && root.hasOpened
        title: ""
        name: versionText.text
        iconName: "icon-alert-circle"
        iconColor: Theme.nosePink
        onCancelRequested: root.controller.ignoreVersion()

        DialogText {
            id: versionText

            text: Tr.now.text("support-view", "You are using an old version of the app. Please upgrade and see if the problem still exists before sending a report.")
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

        DialogText {
            id: logsText

            text: Tr.now.text("login-view", "Unknown error")
        }

        buttons: ActionButton {
            raised: true
            text: Tr.now.text("", "Close")
            onClicked: root.controller.closeLogsProblem()
        }
    }

    component ReportNote: Note {
        Accessible.role: Accessible.StaticText
        Accessible.name: text
    }
}
