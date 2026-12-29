// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick

// What the right button of the mouse opens in a field. It lies over the field.
Item {
    id: root

    // A TextInput or a TextEdit.
    required property var field
    property bool secret: false
    readonly property bool opened: menu.visible

    signal pasteRequested

    Item {
        id: pointer
    }

    TapHandler {
        acceptedButtons: Qt.RightButton
        onTapped: point => {
            pointer.x = point.position.x;
            pointer.y = point.position.y;
            root.field.forceActiveFocus(Qt.MouseFocusReason);
            menu.openFor(pointer, false);
        }
    }

    Menu {
        id: menu

        toTheRight: true

        MenuOption {
            text: Tr.now.text("", "Cut")
            enabled: root.field.selectedText !== "" && !root.secret && !root.field.readOnly
            onTriggered: root.field.cut()
        }

        MenuOption {
            text: Tr.now.text("", "Copy")
            enabled: root.field.selectedText !== "" && !root.secret
            onTriggered: root.field.copy()
        }

        MenuOption {
            text: Tr.now.text("", "Paste")
            enabled: !root.field.readOnly
            onTriggered: root.pasteRequested()
        }

        MenuDivider {}

        MenuOption {
            text: Tr.now.text("", "Select All")
            enabled: root.field.length > 0
            onTriggered: root.field.selectAll()
        }
    }
}
