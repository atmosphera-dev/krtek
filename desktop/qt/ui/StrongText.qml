// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

// A text from `Tr.now.styled` with parts in bold. Qt before 6.11 can't change the weight of our font inside
// of a text, so every word is a text of its own.
Item {
    id: root

    required property string text
    property TextStyle look: Theme.text
    property TextStyle strongLook: Theme.strongText
    property color color: Theme.value
    property color strongColor: Theme.ink

    Layout.fillWidth: true
    implicitHeight: words.implicitHeight
    Accessible.role: Accessible.StaticText
    Accessible.name: marked.text

    MarkedWords {
        id: marked

        marked: root.text
    }

    Flow {
        id: words

        // The space after the last word of a line needs no place.
        readonly property real space: root.look.metrics.advanceWidth(" ")

        width: root.width + space

        Repeater {
            model: marked.words

            Row {
                id: word

                required property var modelData

                rightPadding: words.space

                Repeater {
                    model: word.modelData

                    UiText {
                        required property var modelData

                        // A language without spaces has only one word.
                        width: Math.min(implicitWidth, root.width)
                        look: modelData.strong ? root.strongLook : root.look
                        text: modelData.text
                        color: modelData.strong ? root.strongColor : root.color
                        wrapMode: Text.Wrap
                        Accessible.ignored: true
                    }
                }
            }
        }
    }
}
