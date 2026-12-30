// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

// One of several texts, or none with -1, with room for the longest of them. So what is below it never moves.
Item {
    id: root

    required property list<string> texts
    required property int shown
    property color color: Theme.value
    property TextStyle look: Theme.text
    // They are from `Tr.now.styled`.
    property bool marked: false
    // See `UiText`.
    property bool alert: false
    // The one that is shown, without tags.
    readonly property string spokenText: shown < 0 ? "" : lastSpoken
    // That text writes it itself: all of them are made again when the language changes, and there is a
    // moment without any.
    property string lastSpoken: ""
    // See `DarkPlaces`.
    readonly property real litFrom: 0

    onSpokenTextChanged: {
        if (alert && spokenText !== "")
            Accessible.announce(spokenText, Accessible.Assertive);
    }

    Layout.fillWidth: true
    implicitHeight: childrenRect.height

    Repeater {
        model: root.texts

        MarkedText {
            id: line

            required property int index
            required property string modelData

            width: root.width
            text: modelData
            color: root.color
            look: root.look
            textFormat: root.marked ? Text.StyledText : Text.PlainText
            opacity: index === root.shown ? 1 : 0
            Accessible.role: root.alert ? Accessible.AlertMessage : Accessible.StaticText
            Accessible.ignored: index !== root.shown

            Binding {
                target: root
                property: "lastSpoken"
                value: line.spokenText
                when: line.index === root.shown
                restoreMode: Binding.RestoreNone
            }
        }
    }
}
