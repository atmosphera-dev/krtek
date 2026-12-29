// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

// One of several texts, with room for the longest of them. So what is below it never moves.
Item {
    id: root

    required property list<string> texts
    required property int shown
    property color color: Theme.value

    Layout.fillWidth: true
    implicitHeight: childrenRect.height

    Repeater {
        model: root.texts

        UiText {
            required property int index
            required property string modelData

            width: root.width
            text: modelData
            color: root.color
            wrapMode: Text.Wrap
            opacity: index === root.shown ? 1 : 0
            Accessible.ignored: index !== root.shown
            Accessible.role: Accessible.StaticText
            Accessible.name: text
        }
    }
}
