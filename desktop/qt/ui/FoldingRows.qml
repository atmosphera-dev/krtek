// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// Rows below another one, which come and go together.
Item {
    id: root

    required property bool expanded
    default property alias rows: content.data
    readonly property alias list: content
    // How far they are open.
    property real part: expanded ? 1 : 0
    readonly property real shownHeight: part * content.implicitHeight
    // See `DarkPlaces`.
    readonly property real litFrom: 0

    Layout.fillWidth: true
    implicitWidth: content.implicitWidth
    implicitHeight: shownHeight
    // Not its height: a layout keeps the one that was there when the implicit height becomes 0.
    visible: expanded || part > 0
    clip: part < 1
    opacity: part

    Behavior on part {
        NumberAnimation {
            duration: Theme.dialogMotion
            easing.type: Easing.BezierSpline
            easing.bezierCurve: Theme.easeInOut
        }
    }

    ColumnLayout {
        id: content

        width: parent.width
        enabled: root.expanded
        spacing: 1
    }

    RowPlaces {
        container: content
        outlined: true
        continued: true
    }
}
