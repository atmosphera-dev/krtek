// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// Asks for a search a moment after the last letter, and at once when it is cleared.
FieldInput {
    id: root

    required property string clearText

    signal searched(text: string)

    Layout.fillWidth: true
    implicitWidth: 200
    implicitHeight: 48
    leftPadding: 42
    rightPadding: 42
    // The letters stand where a browser puts them.
    topPadding: 2
    opacity: enabled ? 1 : Theme.dimmed
    Accessible.searchEdit: true
    // What is typed is only the text of a search, so it stays without an owner.
    onEdited: text => {
        value = text;
        if (text === "")
            search();
        else
            pause.restart();
    }

    function search() {
        pause.stop();
        searched(value);
    }

    Timer {
        id: pause

        interval: 200
        onTriggered: root.search()
    }

    background: FieldBox {
        radius: Theme.radius
        color: Theme.panel
        outline: Theme.edge
        focused: root.activeFocus
        hovered: root.hovered

        Icon {
            anchors.left: parent.left
            anchors.leftMargin: 16
            anchors.verticalCenter: parent.verticalCenter
            glyph: "icon-search"
            size: 18
            color: Theme.ink
        }
    }

    IconButton {
        anchors.right: parent.right
        anchors.rightMargin: 16
        anchors.verticalCenter: parent.verticalCenter
        visible: root.length > 0
        iconName: "icon-cross"
        iconSize: 18
        text: root.clearText
        color: Theme.ink
        onClicked: {
            root.forceActiveFocus(Qt.TabFocusReason);
            root.edited("");
        }
    }
}
