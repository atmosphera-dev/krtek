// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// A device of the account. Only the one in use has no cross.
Item {
    id: root

    required property string name
    required property string created
    property bool removing: false
    property string removeName: ""
    readonly property bool isCurrent: removeName === ""

    signal removeRequested

    Layout.fillWidth: true
    implicitHeight: line.implicitHeight + 12 + frame.lineHeight
    implicitWidth: line.implicitWidth + 24
    Accessible.role: Accessible.ListItem
    Accessible.name: isCurrent ? name + ", " + created + ", " + mark.text : name + ", " + created

    RowFrame {
        id: frame

        anchors.fill: parent
        place: root.RowPlace
    }

    RowLayout {
        id: line

        anchors.fill: parent
        anchors.topMargin: 6 + frame.lineHeight
        anchors.bottomMargin: 6
        anchors.leftMargin: 16
        anchors.rightMargin: root.isCurrent ? 16 : 8
        spacing: 8
        enabled: !root.removing

        RowTexts {
            Layout.fillWidth: true
            opacity: root.removing ? 0.4 : 1
            title: root.name
            subtitle: root.created
            subtitleColor: root.removing ? Theme.ink : Theme.value
        }

        UiText {
            id: mark

            visible: root.isCurrent
            text: Tr.now.text("device-management", "Current device")
            color: Theme.value
            Accessible.ignored: true
        }

        IconButton {
            visible: !root.isCurrent
            iconName: "icon-cross-circle"
            text: root.removeName
            color: root.removing ? Theme.ink : Theme.value
            hoverColor: Theme.ink
            onClicked: root.removeRequested()
        }
    }
}
