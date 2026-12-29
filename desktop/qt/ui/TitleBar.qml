// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// The top of a page: its title, and at the right end what belongs to all of the page.
RowLayout {
    id: root

    required property string title
    default property alias actions: actions.data
    readonly property alias titleItem: name

    Layout.fillWidth: true
    Layout.leftMargin: Theme.pageLeft + 4
    Layout.rightMargin: Theme.pageRight
    Layout.minimumHeight: Theme.titleBarHeight
    Layout.maximumHeight: Theme.titleBarHeight
    spacing: 16

    LineText {
        id: name

        Layout.fillWidth: true
        look: Theme.pageTitle
        text: root.title
        // Tab goes on from here into the page. Without this it would start over in the window.
        activeFocusOnTab: activeFocus
        Accessible.role: Accessible.Heading
        Accessible.name: text
        Accessible.focusable: true
    }

    RowLayout {
        id: actions

        spacing: 24
        visible: children.length > 0
    }
}
