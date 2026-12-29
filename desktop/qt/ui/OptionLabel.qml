// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// The name of an option. The chosen one makes room for a check mark.
Item {
    id: root

    required property string text
    property string subtitle: ""
    property bool selected: false
    property bool wraps: true

    property real markRoom: selected ? 32 : 0

    Behavior on markRoom { NumberAnimation { duration: Theme.quick; easing.type: Easing.OutQuad } }

    implicitWidth: texts.implicitWidth + 32
    implicitHeight: texts.implicitHeight

    Icon {
        anchors.verticalCenter: parent.verticalCenter
        x: root.selected ? 0 : -16
        opacity: root.selected ? 1 : 0
        visible: opacity > 0
        glyph: "icon-checkmark"
        color: Theme.hatYellow

        Behavior on x { NumberAnimation { duration: Theme.quick; easing.type: Easing.OutQuad } }
        Behavior on opacity { NumberAnimation { duration: Theme.quick; easing.type: Easing.InQuad } }
    }

    RowTexts {
        id: texts

        anchors.verticalCenter: parent.verticalCenter
        anchors.right: parent.right
        width: root.width - root.markRoom
        title: root.text
        titleColor: root.selected && root.enabled ? Theme.hatYellow : Theme.ink
        subtitle: root.subtitle
        wraps: root.wraps
    }
}
