// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A row of a form: its name, and at the right end what can be changed.
Item {
    id: root

    required property string title
    property bool invalid: false
    // What can be changed has the focus.
    property bool focused: false
    default property alias content: content.data

    // Beside what can be changed.
    signal pressed

    Layout.fillWidth: true
    implicitWidth: line.implicitWidth + 34
    implicitHeight: Theme.rowHeight
    // Its outline is over the lines that it shares with its neighbours.
    z: focused ? 2 : invalid ? 1 : 0

    RowFrame {
        id: frame

        anchors.fill: parent
        place: root.RowPlace
    }

    Rectangle {
        anchors.fill: parent
        anchors.margins: -1
        visible: root.focused || root.invalid
        color: "transparent"
        border.width: Theme.focusWidth
        border.color: root.invalid ? Theme.nosePink : Theme.hatYellow
        topLeftRadius: frame.topLeftRadius > 0 ? frame.topLeftRadius + 1 : 0
        topRightRadius: topLeftRadius
        bottomLeftRadius: frame.bottomLeftRadius > 0 ? frame.bottomLeftRadius + 1 : 0
        bottomRightRadius: bottomLeftRadius
    }

    MouseArea {
        anchors.fill: parent
        onClicked: root.pressed()
    }

    // Both halves have the same width, unless one needs more.
    RowLayout {
        id: line

        anchors.fill: parent
        anchors.leftMargin: 17
        anchors.rightMargin: 17
        spacing: 0
        opacity: root.enabled ? 1 : Theme.dimmed

        UiText {
            Layout.fillWidth: true
            Layout.preferredWidth: 1
            look: Theme.title
            text: root.title
            wrapMode: Text.Wrap
            Accessible.ignored: true
        }

        RowLayout {
            id: content

            Layout.fillWidth: true
            Layout.preferredWidth: 1
            spacing: 0
        }
    }
}
