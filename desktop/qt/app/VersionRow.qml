// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// The version of the app, with a sign when something is wrong with it.
Item {
    id: root

    required property string title
    property string version: ""
    property string problem: ""

    Layout.fillWidth: true
    implicitWidth: line.implicitWidth + 34
    implicitHeight: Theme.rowHeight
    Accessible.role: Accessible.StaticText
    Accessible.name: title + ": " + version
    Accessible.description: problem

    RowFrame {
        anchors.fill: parent
        place: root.RowPlace
    }

    RowLayout {
        id: line

        anchors.fill: parent
        anchors.leftMargin: 17
        anchors.rightMargin: 17
        spacing: 8

        Icon {
            visible: root.problem !== ""
            glyph: "icon-alert-circle"
            color: Theme.nosePink
        }

        LineText {
            Layout.fillWidth: true
            look: Theme.title
            text: root.title
            Accessible.ignored: true
        }

        LineText {
            text: root.version
            color: Theme.value
            Accessible.ignored: true
        }
    }
}
