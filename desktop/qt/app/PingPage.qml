// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

ToolPage {
    id: root

    required property PingController controller

    title: Tr.now.text("tools-feature", "Ping")
    label: Tr.now.text("tools-feature", "IP address or hostname")
    invalidText: Tr.now.text("tools-feature", "Enter an IP address or hostname.")
    invalid: controller.state.isInvalid
    text: controller.state.text
    running: controller.state.isRunning
    available: controller.state.isAvailable
    actionText: controller.state.isRunning ? Tr.now.text("tools-feature", "Stop") : Tr.now.text("tools-feature", "Ping")
    spoken: controller.state.spoken
    onEdited: text => controller.edit(text)
    onEntered: controller.start()
    onActionRequested: controller.state.isRunning ? controller.stop() : controller.start()

    RouteSection {
        routes: root.controller.routes
        note: root.controller.state.routeNote
    }

    // It only grows downwards while a ping runs.
    Section {
        visible: root.controller.state.hasResults
        title: Tr.now.text("tools-feature", "Results")

        Group {
            ColumnLayout {
                Layout.fillWidth: true
                Layout.topMargin: 12
                Layout.bottomMargin: 12
                Layout.leftMargin: 16
                Layout.rightMargin: 16
                spacing: 6

                UiText {
                    Layout.fillWidth: true
                    visible: root.controller.state.destination === ""
                    look: Theme.body
                    text: Tr.now.text("tools-feature", "No ping sent")
                }

                Note {
                    visible: root.controller.state.destination !== ""
                    text: Tr.now.text("tools-feature", "Resolved IP")
                }

                SelectableText {
                    Layout.fillWidth: true
                    visible: text !== ""
                    text: root.controller.state.destination
                }

                Note {
                    visible: text !== ""
                    text: root.controller.state.firstRoute
                    opacity: root.controller.state.hasRouteChanged ? 1 : 0
                    Accessible.ignored: !root.controller.state.hasRouteChanged
                }

                Repeater {
                    model: root.controller.probes

                    RowLayout {
                        id: probe

                        required property string number
                        required property string text
                        required property bool isError

                        Layout.fillWidth: true
                        spacing: 16

                        UiText {
                            visible: text !== ""
                            text: probe.number
                        }

                        Note {
                            text: probe.text
                            color: probe.isError ? Theme.nosePink : Theme.value
                        }
                    }
                }

                // It has its space from the start.
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 6

                    UiText {
                        Layout.fillWidth: true
                        visible: text !== ""
                        look: Theme.body
                        text: root.controller.state.counts
                        wrapMode: Text.Wrap
                    }

                    Note {
                        visible: text !== ""
                        text: root.controller.state.average
                    }

                    Note {
                        visible: text !== ""
                        text: root.controller.state.leftOut
                    }

                    Note {
                        visible: text !== ""
                        text: root.controller.state.message
                        color: Theme.nosePink
                    }
                }
            }
        }
    }
}
