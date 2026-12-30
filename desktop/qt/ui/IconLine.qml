// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A subject icon beside a wrapping explanation, or above a single centered message.
GridLayout {
    id: root

    required property string glyph
    property color color: Theme.hatYellow
    property int iconSize: 22
    property bool stacked: false
    property bool centered: false

    Layout.fillWidth: true
    columns: stacked ? 1 : 2
    columnSpacing: 10
    rowSpacing: columnSpacing

    Icon {
        Layout.alignment: root.stacked ? Qt.AlignHCenter : root.centered ? Qt.AlignVCenter : Qt.AlignTop
        glyph: root.glyph
        size: root.iconSize
        color: root.color
        Accessible.ignored: true
    }
}
