// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

ColumnLayout {
    id: root

    // The `state` of SplitDnsController
    required property var page

    signal switchRequested(on: bool)
    signal editRequested

    spacing: Theme.groupGap

    Note {
        visible: text !== ""
        text: root.page.warning
        color: Theme.nosePink
    }

    Group {
        SwitchRow {
            title: Tr.now.text("split-dns-feature", "Use Split DNS")
            wraps: true
            on: root.page.isOn
            enabled: root.page.canSwitch
            onChangeRequested: on => root.switchRequested(on)
        }
    }

    Group {
        Values {
            title: Tr.now.text("split-dns-feature", "Domains")
            values: root.page.domains
        }

        Values {
            title: Tr.now.text("split-dns-feature", "DNS server IP")
            values: [root.page.resolver]
            hasNote: true
            note: root.page.resolverNote
        }

        Values {
            title: Tr.now.text("split-dns-feature", "Connection")
            values: [root.page.path]
        }

        Values {
            title: Tr.now.text("split-dns-feature", "Local network")
            values: [root.page.rule]
        }
    }

    // Where split DNS is used, what keeps it from being used, or why it could not be changed. The longest
    // of these takes two lines, and the button below stays in place.
    LiveNote {
        Layout.minimumHeight: 2 * look.lineHeight
        text: root.page.status
        color: root.page.statusIsProblem ? Theme.nosePink : Theme.value
    }

    ColumnLayout {
        Layout.fillWidth: true
        spacing: 4

        ActionButton {
            Layout.bottomMargin: Theme.sectionGap
            kind: ActionButton.Secondary
            text: Tr.now.text("split-dns-feature", "Edit Split DNS")
            onClicked: root.editRequested()
        }

        Explanation {
            glyph: "shield"
            lead: true
            text: Tr.now.text("split-dns-feature", "Away from home, Krtek won’t ask any other DNS server.")
        }

        Divider {}

        Explanation {
            glyph: "dns"
            text: Tr.now.text("split-dns-feature", "DNS answers do not add local network rules. Use full names, like nas.lan; bare names are not expanded.")
        }

        Divider {}

        Explanation {
            glyph: "alt-route"
            text: Tr.now.text("split-dns-feature", "Apps with their own secure DNS (for example Chrome) skip split DNS. Turn it off to use it.")
        }
    }

    component Explanation: IconLine {
        id: line

        required property string text
        property bool lead: false

        iconSize: 20
        columnSpacing: Theme.sectionGap

        Note {
            // Keep the guarantee on short lines without splitting a translation.
            Layout.maximumWidth: line.lead ? 17 * look.size : Infinity
            look: line.lead ? Theme.strongText : Theme.text
            color: line.lead ? Theme.ink : Theme.value
            text: line.text
        }
    }

    component Divider: Rectangle {
        Layout.fillWidth: true
        implicitHeight: 1
        color: Theme.edge
    }

    // Without values the row is not there.
    component Values: Item {
        id: entry

        required property string title
        required property list<string> values
        // Its line stays there without a text, so that nothing moves.
        property bool hasNote: false
        property string note: ""

        Layout.fillWidth: true
        implicitHeight: Math.max(Theme.rowHeight, column.implicitHeight + frame.lineHeight + 16)
        visible: values.length > 0 && values[0] !== ""

        RowFrame {
            id: frame

            anchors.fill: parent
            place: entry.RowPlace
        }

        ColumnLayout {
            id: column

            anchors.fill: parent
            anchors.topMargin: frame.lineHeight + 8
            anchors.bottomMargin: 8
            anchors.leftMargin: 16
            anchors.rightMargin: 16
            spacing: 2

            Note {
                text: entry.title
                Accessible.role: Accessible.Heading
                Accessible.name: text
            }

            Repeater {
                model: entry.values

                SelectableText {
                    required property string modelData

                    Layout.fillWidth: true
                    look: Theme.body
                    text: modelData
                }
            }

            Note {
                Layout.minimumHeight: look.lineHeight
                visible: entry.hasNote
                text: entry.note
            }
        }
    }
}
