// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick

// Explains a setting in a dialog. Each of the `texts` is a paragraph.
IconButton {
    id: root

    required property list<string> texts
    property string heading: ""
    property string subject: "info"
    property alias warning: dialog.warning
    property alias splitAt: dialog.splitAt
    property alias important: dialog.important
    property alias caution: dialog.caution
    property alias emphasizeTail: dialog.emphasizeTail
    // They are from `Tr.now.styled`.
    property bool marked: false
    property bool explains: false

    iconName: "icon-info-circle"
    text: Tr.now.text("accessibility", "More information")
    onClicked: explains = true

    InfoDialog {
        id: dialog

        shown: root.explains
        heading: root.heading
        subject: root.subject
        texts: root.texts
        marked: root.marked
        onCancelRequested: root.explains = false
    }
}
