// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// A card around some lines, as high as they are.
Rectangle {
    id: root

    default property alias contents: inside.data

    Layout.fillWidth: true
    implicitHeight: inside.implicitHeight + inside.anchors.topMargin + inside.anchors.bottomMargin
    radius: Theme.radius
    color: Theme.panel
    border.color: Theme.edge

    ColumnLayout {
        id: inside

        anchors.fill: parent
        anchors.leftMargin: 17
        anchors.rightMargin: anchors.leftMargin
        anchors.topMargin: 13
        anchors.bottomMargin: anchors.topMargin
    }
}
