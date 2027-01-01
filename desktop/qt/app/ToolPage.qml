// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// A field and a button, which stay while the results scroll below them. The results come and go with every
// run, and the button must not move with them.
PageFrame {
    id: root

    required property string label
    // Takes the place of the label when the text can't be used.
    required property string invalidText
    required property bool invalid
    required property string text
    required property bool running
    // Whether the service can do this at all.
    required property bool available
    required property string actionText
    // It can't be stopped, so the button waits for the end.
    property bool waiting: false

    // Read to screen readers when it changes.
    required property string spoken

    signal edited(text: string)
    signal entered
    signal actionRequested

    onSpokenChanged: {
        if (spoken !== "")
            Accessible.announce(spoken);
    }

    header: Section {
        FilledField {
            label: root.label
            problemText: root.invalid ? root.invalidText : ""
            value: root.text
            readOnly: root.running
            enabled: root.available
            onEdited: text => root.edited(text)
            onAccepted: root.entered()
        }

        ActionButton {
            kind: ActionButton.Main
            text: root.actionText
            enabled: root.available
            waiting: root.waiting
            onClicked: root.actionRequested()
        }
    }
}
