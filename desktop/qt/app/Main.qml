// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// The two columns. The left one is the same on every page, and pages open in the right one.
Window {
    id: window

    required property FrameController frame
    required property PageStack pages

    width: Theme.windowWidth
    height: Theme.windowHeight
    minimumWidth: Theme.smallestWindowWidth
    minimumHeight: Theme.smallestWindowHeight
    title: "Krtek"
    color: Theme.background

    Binding {
        target: Theme
        property: "windowSize"
        value: Qt.size(window.width, window.height)
    }

    // Keys that nothing else has used arrive here.
    FocusScope {
        anchors.fill: parent
        focus: true
        Keys.onPressed: event => event.accepted = window.frame.pressKey(event.key, event.modifiers)

        RowLayout {
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            anchors.horizontalCenter: parent.horizontalCenter
            // Both columns grow until they are as wide as they get. The rest goes around them.
            width: Math.min(parent.width, Theme.leftColumnMost + Theme.rightColumnMost)
            spacing: 0

            StatusColumn {
                Layout.fillHeight: true
                Layout.preferredWidth: Theme.leftColumnWidth
                frame: window.frame
            }

            PageHost {
                Layout.fillHeight: true
                Layout.fillWidth: true
                pages: window.pages
            }
        }
    }

    // Asks before login is opened for a removed device, since that also unblocks the internet.
    ConfirmDialog {
        slim: true
        shown: window.frame.asksToUnblock
        title: ""
        name: text
        iconName: "icon-info-circle"
        text: Tr.now.text("device-management", "Going to login will unblock the Internet on this device.")
        cancelText: Tr.now.text("", "Back")
        confirmText: Tr.now.text("device-management", "Go to login")
        destructive: true
        onCancelRequested: window.frame.stayBlocked()
        onConfirmed: window.frame.unblockAndLogIn()
    }

    TroubleshootingDialog {
        shown: window.frame.showsTroubleshooting
        details: window.frame.notice.troubleshooting.details
        steps: window.frame.notice.troubleshooting.steps
        advice: Tr.now.text("troubleshoot", "If these steps do not work please send a problem report.")
        reportText: Tr.now.text("in-app-notifications", "Send problem report")
        onCancelRequested: window.frame.closeTroubleshooting()
        onReportRequested: window.frame.sendProblemReport()
    }
}
