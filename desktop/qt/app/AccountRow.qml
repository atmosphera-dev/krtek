// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// Something about the account under its name. The height is the same with and without buttons.
Item {
    id: root

    required property string label
    default property alias line: line.data

    Layout.fillWidth: true
    implicitHeight: column.implicitHeight + 16 + frame.lineHeight
    implicitWidth: column.implicitWidth + 24

    RowFrame {
        id: frame

        anchors.fill: parent
        place: root.RowPlace
    }

    ColumnLayout {
        id: column

        anchors.fill: parent
        anchors.topMargin: 8 + frame.lineHeight
        anchors.bottomMargin: 8
        anchors.leftMargin: 16
        anchors.rightMargin: 8
        spacing: 0

        UiText {
            text: root.label
            color: Theme.value
        }

        RowLayout {
            id: line

            Layout.minimumHeight: 40
            spacing: 14
        }
    }
}
