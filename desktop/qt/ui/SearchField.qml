// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// Asks for a search a moment after the last letter, and at once when it is cleared.
FieldInput {
    id: root

    required property string clearText
    // With larger icons that are as pale as the placeholder.
    property bool isPale: false

    signal searched(text: string)

    Layout.fillWidth: true
    implicitWidth: 200
    implicitHeight: 48
    leftPadding: isPale ? 43 : 42
    rightPadding: leftPadding
    // The letters stand where a browser puts them.
    topPadding: 2
    // Only what is in the box is dimmed.
    placeholderTextColor: enabled ? Theme.value : Qt.alpha(Theme.ink, 0.2)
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
            anchors.leftMargin: root.isPale ? 14 : 16
            anchors.verticalCenter: parent.verticalCenter
            glyph: "icon-search"
            size: root.isPale ? 24 : 18
            color: root.isPale || !root.enabled ? root.placeholderTextColor : Theme.ink
        }
    }

    IconButton {
        anchors.right: parent.right
        anchors.rightMargin: root.isPale ? 14 : 16
        anchors.verticalCenter: parent.verticalCenter
        visible: root.length > 0
        iconName: root.isPale ? "icon-cross-circle" : "icon-cross"
        iconSize: root.isPale ? 24 : 18
        text: root.clearText
        color: root.isPale ? Theme.value : Theme.ink
        hoverColor: root.isPale ? Theme.chevron : Theme.hatYellow
        onClicked: {
            root.forceActiveFocus(Qt.TabFocusReason);
            root.edited("");
        }
    }
}
