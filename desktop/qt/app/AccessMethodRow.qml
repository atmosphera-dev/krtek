// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// A way to reach Mullvad's API, with what the last test has found.
Item {
    id: root

    required property string name
    property string status: ""
    property bool isTesting: false
    property bool hasResult: false
    property bool isReachable: false
    property bool isInUse: false
    property bool isOn: false
    // The user has made it.
    property bool isOwn: false
    property list<string> help: []
    property string helpIcon: ""
    property bool hasDnsWarning: false

    signal turned(on: bool)
    signal useRequested
    signal testRequested
    signal editRequested
    signal deleteRequested

    Layout.fillWidth: true
    implicitWidth: line.implicitWidth + 24
    implicitHeight: Theme.rowHeight
    Accessible.role: Accessible.ListItem
    Accessible.name: name
    Accessible.description: status

    RowFrame {
        id: frame

        anchors.fill: parent
        place: root.RowPlace
    }

    RowLayout {
        id: line

        anchors.fill: parent
        anchors.topMargin: frame.lineHeight
        anchors.leftMargin: 16
        anchors.rightMargin: 8
        spacing: 12

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            LineText {
                Layout.fillWidth: true
                look: Theme.title
                text: root.name
                Accessible.ignored: true
            }

            RowLayout {
                visible: root.status !== ""
                spacing: 0

                Spinner {
                    Layout.rightMargin: 4
                    visible: root.isTesting
                    size: 16
                }

                Dot {
                    Layout.rightMargin: 8
                    visible: root.hasResult
                    implicitWidth: 10
                    implicitHeight: 10
                    radius: 5
                    color: root.isReachable ? Theme.hatYellow : Theme.nosePink
                }

                LineText {
                    Layout.fillWidth: true
                    text: root.status
                    color: Theme.value
                    Accessible.ignored: true
                }
            }
        }

        InfoButton {
            visible: root.help.length > 0
            description: root.name
            texts: root.help
            subject: root.helpIcon
            splitAt: root.hasDnsWarning ? 0 : -1
            important: root.hasDnsWarning ? 1 : -1
        }

        IconButton {
            id: more

            iconName: "icon-more-horizontal-circle"
            text: Tr.now.text("", "More actions")
            description: root.name
            onClicked: menu.openFor(more, visualFocus)

            Menu {
                id: menu

                gap: 0
                inset: 8

                MenuOption {
                    implicitWidth: 130
                    look: Theme.title
                    text: Tr.now.text("", "Use")
                    dimmed: 0.4
                    enabled: !root.isInUse
                    onTriggered: root.useRequested()
                }

                MenuOption {
                    look: Theme.title
                    text: Tr.now.text("", "Test")
                    onTriggered: root.testRequested()
                }

                MenuDivider {
                    visible: root.isOwn
                }

                MenuOption {
                    look: Theme.title
                    visible: root.isOwn
                    text: Tr.now.text("", "Edit")
                    onTriggered: root.editRequested()
                }

                MenuOption {
                    look: Theme.title
                    visible: root.isOwn
                    text: Tr.now.text("", "Delete")
                    onTriggered: root.deleteRequested()
                }
            }
        }

        SwitchButton {
            text: root.name
            on: root.isOn
            onChangeRequested: on => root.turned(on)
        }
    }
}
