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
    scrollArea: area
    Keys.onPressed: event => event.accepted = area.pageKey(event.key, event.modifiers)

    component Card: Rectangle {
        default property alias contents: inside.data

        Layout.fillWidth: true
        implicitHeight: inside.implicitHeight + inside.anchors.topMargin + inside.anchors.bottomMargin
        radius: Theme.radius
        color: Theme.panel
        border.color: Theme.edge

        ColumnLayout {
            id: inside

            anchors.fill: parent
            anchors.leftMargin: 17
            anchors.rightMargin: anchors.leftMargin
            anchors.topMargin: 13
            anchors.bottomMargin: anchors.topMargin
        }
    }

    component Commands: Card {
        id: card

        required property string commands

        SelectableText {
            id: command

            Layout.fillWidth: true
            activeFocusOnTab: true
            look: Theme.strongText
            text: card.commands

            FocusRing {
                visible: command.activeFocus
                innerRadius: 4
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.topMargin: 24
        anchors.bottomMargin: 40
        spacing: Theme.groupGap

        ScrollArea {
            id: area

            Layout.fillWidth: true
            Layout.fillHeight: true
            contentHeight: instructions.implicitHeight

            Item {
                x: Theme.pageLeft
                width: area.viewWidth - Theme.pageLeft - Theme.pageRight
                height: Math.max(area.height, area.contentHeight)

                ColumnLayout {
                    id: instructions

                    readonly property bool known: root.controller.isServiceOff || root.controller.isServiceFailing
                    readonly property string problem: root.controller.isServiceOff
                        ? Tr.now.text("launch-view", "Krtek’s system service is off. To turn it on:")
                        : Tr.now.text("launch-view", "Krtek’s system service can’t be started. The network can stay blocked until it runs again. To see why it fails:")
                    readonly property list<string> parts: Tr.now.separateLastSentence(problem)

                    anchors.centerIn: parent
                    width: parent.width
                    spacing: Theme.compact ? Theme.sectionGap : Theme.groupGap

                    UiText {
                        Layout.fillWidth: true
                        look: Theme.strongText
                        color: Theme.value
                        text: Tr.now.text("launch-view", "Connecting to Krtek system service...")
                        wrapMode: Text.Wrap
                        alert: true
                    }

                    Card {
                        visible: !instructions.known
                        color: Theme.noticeTrack
                        border.color: Theme.noticeEdge

                        IconLine {
                            glyph: "error"
                            color: Theme.nosePink
                            centered: true

                            UiText {
                                readonly property string message: Tr.now.text("launch-view", "Unable to contact the Krtek system service, your connection might be unsecure. Please troubleshoot or send a problem report by clicking the \"Learn more\" button.")

                                Layout.fillWidth: true
                                look: Theme.body
                                text: Tr.now.boldLead(message)
                                textFormat: Text.StyledText
                                wrapMode: Text.Wrap
                                Accessible.name: message
                            }
                        }
                    }

                    IconLine {
                        Layout.rightMargin: Theme.compact ? Theme.sectionGap : 0
                        visible: instructions.known
                        centered: true
                        glyph: root.controller.isServiceOff ? "power-settings-new" : "error"
                        color: root.controller.isServiceOff ? Theme.hatYellow : Theme.nosePink

                        UiText {
                            Layout.fillWidth: true
                            look: Theme.title
                            color: root.controller.isServiceOff ? Theme.ink : Theme.nosePink
                            text: instructions.parts[0]
                            wrapMode: Text.Wrap
                            alert: true
                            Accessible.name: instructions.problem
                        }
                    }

                    UiText {
                        Layout.fillWidth: true
                        visible: instructions.known && text !== ""
                        text: instructions.parts[1]
                        wrapMode: Text.Wrap
                        // Already read as part of the alert.
                        Accessible.ignored: true
                    }

                    Commands {
                        visible: instructions.known || root.controller.isServiceSilent
                        commands: root.controller.isServiceOff ? root.controller.startCommand
                            : root.controller.isServiceFailing ? root.controller.logCommand
                            : root.controller.restartCommand
                    }

                    UiText {
                        Layout.fillWidth: true
                        visible: recovery.visible
                        text: Tr.now.text("launch-view", "To get back online without Krtek:")
                        wrapMode: Text.Wrap
                    }

                    Commands {
                        id: recovery

                        visible: root.controller.isServiceFailing && commands !== ""
                        commands: root.controller.resetCommands
                    }
                }
            }
        }

        // Reserve the same footer when only the start command is shown.
        Item {
            Layout.fillWidth: true
            Layout.leftMargin: Theme.pageLeft + 16
            Layout.rightMargin: Theme.pageRight + 16
            implicitHeight: help.implicitHeight

            ActionButton {
                id: help

                anchors.fill: parent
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
