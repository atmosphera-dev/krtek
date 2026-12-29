// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// The Wi-Fi names or the IP ranges, with a field to add another one.
ColumnLayout {
    id: root

    required property string title
    // Rows of {key, text}
    required property var entries
    required property string label
    required property string typed
    required property string problemText
    required property string addCurrentText
    required property bool canAddCurrent
    // The conditions are off.
    required property bool dimmed
    // They are off, or being saved.
    required property bool locked

    signal edited(text: string)
    signal addRequested
    signal addCurrentRequested
    signal removeRequested(key: string)

    // Whoever adds or removes something goes on with the field.
    function add() {
        addRequested();
        field.focusInput();
    }

    Layout.fillWidth: true
    spacing: Theme.sectionGap

    Heading {
        text: root.title
        opacity: root.dimmed ? Theme.dimmed : 1
    }

    Group {
        visible: entryRows.count > 0

        Repeater {
            id: entryRows

            model: root.entries

            Entry {}
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 12

        FilledField {
            id: field

            label: root.label
            value: root.typed
            // What was typed before switching off has to be cleared before saving.
            enabled: !root.locked || root.typed !== ""
            onEdited: text => root.edited(text)
            onAccepted: {
                if (!root.locked)
                    root.add();
            }
        }

        TextAction {
            text: Tr.now.text("wireguard-tunnel-feature", "Add")
            enabled: !root.locked
            onClicked: root.add()
        }
    }

    Note {
        visible: text !== ""
        text: root.problemText
        color: Theme.nosePink
        Accessible.role: Accessible.AlertMessage
        Accessible.name: text
    }

    // The name changes with the network, and must not change the height of the page.
    TextAction {
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        Layout.maximumWidth: implicitWidth
        text: root.addCurrentText
        singleLine: true
        enabled: !root.locked && root.canAddCurrent
        onClicked: root.addCurrentRequested()
    }

    component Entry: Item {
        id: entry

        required property string key
        required property string text

        Layout.fillWidth: true
        implicitHeight: Theme.rowHeight + frame.lineHeight

        RowFrame {
            id: frame

            anchors.fill: parent
            place: entry.RowPlace
        }

        RowLayout {
            anchors.fill: parent
            anchors.topMargin: frame.lineHeight
            anchors.leftMargin: 16
            anchors.rightMargin: 16
            spacing: 10

            LineText {
                Layout.fillWidth: true
                look: Theme.body
                text: entry.text
                opacity: root.dimmed ? Theme.dimmed : 1
            }

            IconButton {
                iconName: "close"
                text: Tr.now.text("wireguard-tunnel-feature", "Remove %(name)s", { name: entry.text })
                enabled: !root.locked
                // The button goes away with its row.
                onClicked: {
                    field.focusInput();
                    root.removeRequested(entry.key);
                }
            }
        }
    }
}
