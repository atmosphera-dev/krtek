// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

// An optional introduction, the picture at its own aspect ratio, then its caption.
ColumnLayout {
    id: root

    // The name of an `Illustration`.
    required property string picture
    // For screen readers.
    property string pictureText: ""
    property string lead: ""
    property string explanation: ""
    property string glyph: ""
    required property string caption
    readonly property bool compact: Theme.compact && lead !== ""

    spacing: lead === "" ? 8 : compact ? 6 : 12

    ColumnLayout {
        Layout.leftMargin: 4
        Layout.rightMargin: 4
        visible: root.lead !== ""
        spacing: root.compact ? 4 : 8

        UiText {
            Layout.fillWidth: true
            look: root.compact ? Theme.strongText : Theme.title
            text: root.lead
            wrapMode: Text.Wrap
        }

        Note {
            text: root.explanation
        }
    }

    Illustration {
        readonly property real aspect: implicitWidth / Math.max(1, implicitHeight)

        Layout.fillWidth: true
        Layout.alignment: Qt.AlignHCenter
        Layout.maximumWidth: root.compact ? 80 * aspect : Infinity
        Layout.preferredHeight: width / Math.max(1, aspect)
        name: root.picture
        Accessible.role: Accessible.Graphic
        Accessible.name: root.pictureText
        Accessible.ignored: root.pictureText === ""
    }

    Note {
        visible: root.glyph === ""
        text: root.caption
    }

    Group {
        visible: root.glyph !== ""

        IconLine {
            Layout.leftMargin: root.compact ? 8 : 12
            Layout.rightMargin: Layout.leftMargin
            Layout.topMargin: root.compact ? 6 : 12
            Layout.bottomMargin: Layout.topMargin
            centered: true
            glyph: visible ? root.glyph : "info"

            UiText {
                Layout.fillWidth: true
                text: root.caption
                wrapMode: Text.Wrap
            }
        }
    }
}
