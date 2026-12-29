// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// The name of a setting, above its options.
Item {
    id: root

    required property string title
    // At the right end, such as a button that explains the setting.
    default property alias actions: actions.data

    function flash() {
        frame.flash();
    }

    Layout.fillWidth: true
    implicitWidth: line.implicitWidth + 32
    implicitHeight: Math.max(Theme.rowHeight, line.implicitHeight + 10)

    RowFrame {
        id: frame

        anchors.fill: parent
        place: root.RowPlace
    }

    RowLayout {
        id: line

        anchors.fill: parent
        anchors.leftMargin: 17
        anchors.rightMargin: actions.visible ? 9 : 17
        spacing: 8

        UiText {
            Layout.fillWidth: true
            look: Theme.title
            text: root.title
            wrapMode: Text.Wrap
            opacity: root.enabled ? 1 : 0.4
            Accessible.role: Accessible.Heading
            Accessible.name: text
        }

        RowLayout {
            id: actions

            spacing: 8
            visible: children.length > 0
        }
    }
}
