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

            // One that is wider than a line goes on in the next one.
            Flow {
                id: word

                required property var modelData
                // Of all pieces next to each other.
                readonly property real natural: pieces.count > 0 ? (pieces.itemAt(pieces.count - 1) as WordPiece).end : 0

                width: Math.min(natural, root.width) + words.space
                rightPadding: words.space

                Repeater {
                    id: pieces

                    model: word.modelData

                    WordPiece {
                        required property int index
                        required property var modelData

                        end: implicitWidth + (index > 0 ? (pieces.itemAt(index - 1) as WordPiece).end : 0)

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
