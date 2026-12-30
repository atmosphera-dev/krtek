// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// Shown while the service can't be reached.
Page {
    id: root

    required property LaunchController controller
    property bool explains: false

    title: "Krtek"

    ColumnLayout {
        anchors.fill: parent
        anchors.leftMargin: Theme.pageLeft
        anchors.rightMargin: Theme.pageRight
        anchors.topMargin: 24
        anchors.bottomMargin: 24
        spacing: 48

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            UiText {
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width
                color: Theme.faint
                text: Tr.now.text("launch-view", "Connecting to Krtek system service...")
                wrapMode: Text.Wrap
                horizontalAlignment: Text.AlignHCenter
                Accessible.role: Accessible.AlertMessage
                Accessible.name: text
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.margins: 16
            spacing: 16

            UiText {
                Layout.fillWidth: true
                look: Theme.strongText
                text: root.controller.isServiceOff
                    ? Tr.now.text("launch-view", "Krtek’s system service is off. To turn it on:")
                    : root.controller.isServiceFailing
                    ? Tr.now.text("launch-view", "Krtek’s system service can’t be started. The network can stay blocked until it runs again. To see why it fails:")
                    : Tr.now.text("launch-view", "Unable to contact the Krtek system service, your connection might be unsecure. Please troubleshoot or send a problem report by clicking the \"Learn more\" button.")
                wrapMode: Text.Wrap
                Accessible.role: root.controller.isServiceOff || root.controller.isServiceFailing ? Accessible.AlertMessage : Accessible.StaticText
                Accessible.name: text
            }

            // To be copied into a terminal.
            SelectableText {
                Layout.fillWidth: true
                visible: root.controller.isServiceOff || root.controller.isServiceFailing || root.controller.isServiceSilent
                look: Theme.strongText
                text: root.controller.isServiceOff ? root.controller.startCommand : root.controller.isServiceFailing ? root.controller.logCommand : root.controller.restartCommand
            }

            UiText {
                Layout.fillWidth: true
                visible: root.controller.isServiceFailing
                look: Theme.strongText
                text: Tr.now.text("launch-view", "To get back online without Krtek:")
                wrapMode: Text.Wrap
                Accessible.role: Accessible.StaticText
                Accessible.name: text
            }

            SelectableText {
                Layout.fillWidth: true
                visible: root.controller.isServiceFailing
                look: Theme.strongText
                text: root.controller.resetCommands
            }

            ActionButton {
                slim: true
                visible: !root.controller.isServiceOff
                text: Tr.now.text("", "Learn more")
                onClicked: root.explains = true
            }
        }
    }

    TroubleshootingDialog {
        shown: root.explains
        stepsGap: 0
        details: Tr.now.text("launch-view", "The Krtek background process failed to start. The background process is responsible for the security, kill switch, and the VPN tunnel. Please try:")
        steps: [
            Tr.now.text("launch-view", "Restarting the Krtek background process"),
            Tr.now.text("launch-view", "Restarting your computer"),
            Tr.now.text("launch-view", "Reinstalling the app"),
            Tr.now.text("launch-view", "Disabling third party antivirus software")
        ]
        advice: Tr.now.text("launch-view", "If these steps do not work please send a problem report.")
        reportText: Tr.now.text("launch-view", "Send problem report")
        onCancelRequested: root.explains = false
        onReportRequested: {
            root.explains = false;
            root.controller.sendProblemReport();
        }
    }
}
