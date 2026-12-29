// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// The title of a row and what is said about it.
ColumnLayout {
    id: root

    required property string title
    property color titleColor: Theme.ink
    property TextStyle titleLook: Theme.title
    property string subtitle: ""
    property color subtitleColor: Theme.value
    property TextStyle subtitleLook: Theme.text
    // As many lines as it takes, instead of one that is cut.
    property bool wraps: false

    spacing: 0

    LineText {
        objectName: "title"
        Layout.fillWidth: true
        look: root.titleLook
        text: root.title
        color: root.titleColor
        wrapMode: root.wraps ? Text.Wrap : Text.NoWrap
        maximumLineCount: root.wraps ? 100 : 1
        Accessible.ignored: true
    }

    LineText {
        Layout.fillWidth: true
        visible: text !== ""
        look: root.subtitleLook
        text: root.subtitle
        color: root.subtitleColor
        wrapMode: root.wraps ? Text.Wrap : Text.NoWrap
        maximumLineCount: root.wraps ? 100 : 1
        Accessible.ignored: true
    }
}
