// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

// A picture as wide as the page, and what is said about it.
ColumnLayout {
    id: root

    // The name of an `Illustration`.
    required property string picture
    // For screen readers.
    property string pictureText: ""
    property string warning: ""
    required property list<string> texts

    spacing: 8

    Illustration {
        Layout.fillWidth: true
        Layout.preferredHeight: width * implicitHeight / Math.max(1, implicitWidth)
        name: root.picture
        Accessible.role: Accessible.Graphic
        Accessible.name: root.pictureText
        Accessible.ignored: root.pictureText === ""
    }

    ColumnLayout {
        spacing: 16

        Note {
            visible: text !== ""
            look: Theme.strongText
            text: root.warning
            Accessible.role: Accessible.StaticText
            Accessible.name: text
        }

        Repeater {
            model: root.texts

            Note {
                required property string modelData

                text: modelData
                Accessible.role: Accessible.StaticText
                Accessible.name: text
            }
        }
    }
}
