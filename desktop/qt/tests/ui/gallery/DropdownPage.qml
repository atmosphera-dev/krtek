// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

Item {
    id: page

    readonly property var paths: [
        { value: "tunnel", text: "Through WireGuard", help: "The server is behind the tunnel." },
        { value: "local", text: "Over the local network", help: "The server is in a network that a rule lets through, and this text is long." },
        { value: "direct", text: "Directly" }
    ]

    RowLayout {
        width: parent.width
        spacing: 24

        ColumnLayout {
            Layout.alignment: Qt.AlignTop
            spacing: 16
            Dropdown { id: first; label: "Connection"; options: page.paths; value: "local"; placeholder: "Choose" }
            Group { ActionRow { title: "What is below"; opensPage: true } ActionRow { title: "Stays where it is" } ActionRow { title: "And is covered" } ActionRow { title: "By the menu" } }
        }
        ColumnLayout {
            Layout.alignment: Qt.AlignTop
            spacing: 16
            Dropdown { label: "Connection"; options: page.paths; placeholder: "Choose a local network" }
            Dropdown { label: "Connection"; options: page.paths; value: "direct"; enabled: false }
            RowLayout {
                Layout.leftMargin: 200
                IconButton { id: more; iconName: "more-vert"; text: "More" }
            }
        }
    }

    Menu {
        id: menu
        MenuTitle { text: "Sweden" }
        MenuOption { text: "Edit"; iconName: "edit" }
        MenuOption { text: "Not now"; iconName: "add"; enabled: false }
        MenuDivider {}
        MenuOption { text: "Delete list"; iconName: "delete" }
    }

    Component.onCompleted: {
        first.forceActiveFocus();
        Qt.callLater(() => first.click());
    }
}
