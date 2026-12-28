// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A value with its name. It can be selected and copied. The row stays when there is none.
Item {
    id: root

    required property string title
    property string value: ""

    Layout.fillWidth: true
    implicitHeight: Math.max(Theme.rowHeight, line.implicitHeight + 12)
    implicitWidth: line.implicitWidth + 32

    RowFrame {
        anchors.fill: parent
        place: root.RowPlace
    }

    RowLayout {
        id: line

        anchors.fill: parent
        anchors.leftMargin: 16
        anchors.rightMargin: 16
        spacing: 10

        UiText {
            look: Theme.title
            color: Theme.value
            text: root.title
            Accessible.ignored: true
        }

        TextEdit {
            Layout.fillWidth: true
            font: Theme.text.font
            color: Theme.ink
            selectionColor: Theme.hatYellow
            selectedTextColor: Theme.background
            text: root.value
            textFormat: TextEdit.PlainText
            wrapMode: TextEdit.Wrap
            horizontalAlignment: TextEdit.AlignRight
            readOnly: true
            selectByMouse: true
            activeFocusOnPress: true
            Accessible.role: Accessible.StaticText
            Accessible.name: root.title + ": " + root.value
        }
    }
}
