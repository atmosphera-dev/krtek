// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// Rows below another one, which come and go together.
Item {
    id: root

    required property bool expanded
    default property alias rows: content.data
    property real shownHeight: expanded ? content.implicitHeight : 0

    Layout.fillWidth: true
    // A layout takes an implicit height of 0 for a missing one, and keeps the height that was there.
    Layout.preferredHeight: shownHeight
    implicitWidth: content.implicitWidth
    implicitHeight: shownHeight
    visible: expanded || shownHeight > 0
    clip: shownHeight < content.implicitHeight

    Behavior on shownHeight { NumberAnimation { duration: Theme.dialogMotion; easing.type: Easing.OutQuad } }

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
