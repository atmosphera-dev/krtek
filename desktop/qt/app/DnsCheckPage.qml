// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

ToolPage {
    id: root

    required property DnsCheckController controller

    title: Tr.now.text("tools-feature", "DNS check")
    label: Tr.now.text("tools-feature", "Domain name")
    invalidText: Tr.now.text("tools-feature", "Enter a domain name.")
    invalid: controller.state.isInvalid
    text: controller.state.text
    running: controller.state.isRunning
    available: controller.state.isAvailable
    actionText: Tr.now.text("tools-feature", "Check")
    waiting: controller.state.isRunning
    onEdited: text => controller.edit(text)
    onEntered: controller.start()
    onActionRequested: controller.start()

    Announcer {
        text: root.controller.state.spoken
    }

    RouteSection {
        routes: root.controller.routes
        note: root.controller.state.routeNote
    }

    Section {
        visible: root.controller.state.hasAnswers
        title: Tr.now.text("tools-feature", "Answers")

        Group {
            ToolRow {
                first: true
                visible: title !== ""
                title: root.controller.state.errorText
            }

            Repeater {
                model: root.controller.answers

                ToolRow {
                    id: answer

                    required property int index
                    required property string family
                    required property string status
                    required property bool succeeded
                    required property string detail
                    required property list<string> addresses
                    required property bool isEmpty

                    first: index === 0
                    title: family

                    Note {
                        text: answer.status
                        color: answer.succeeded ? Theme.value : Theme.nosePink
                    }

                    Note {
                        visible: text !== ""
                        text: answer.detail
                        color: Theme.nosePink
                    }

                    Repeater {
                        model: answer.addresses

                        SelectableText {
                            required property string modelData

                            Layout.fillWidth: true
                            text: modelData
                        }
                    }

                    Note {
                        visible: answer.isEmpty
                        text: Tr.now.text("tools-feature", "No records")
                    }
                }
            }

            ToolRow {
                visible: root.controller.state.latency !== ""
                title: Tr.now.text("tools-feature", "Latency")

                Note {
                    text: root.controller.state.latency
                }
            }
        }
    }
}
