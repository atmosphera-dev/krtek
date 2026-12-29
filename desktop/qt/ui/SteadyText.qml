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
    // The one that is shown, without tags.
    readonly property string spokenText: shown >= 0 && repeater.count > shown ? (repeater.itemAt(shown) as MarkedText).spokenText : ""

    Layout.fillWidth: true
    implicitHeight: childrenRect.height

    Repeater {
        id: repeater

        model: root.texts

        MarkedText {
            required property int index
            required property string modelData

            width: root.width
            text: modelData
            color: root.color
            look: root.look
            textFormat: root.marked ? Text.StyledText : Text.PlainText
            opacity: index === root.shown ? 1 : 0
            Accessible.ignored: index !== root.shown
        }
    }
}
