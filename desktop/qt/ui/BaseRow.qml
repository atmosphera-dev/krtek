// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A row that can be pressed. The height is fixed, so nothing that is shown in it can move the rows below.
BaseButton {
    id: root

    property int level: 0

    // Shows where the user has been taken to.
    function flash() {
        frame.flash();
    }

    Layout.fillWidth: true
    implicitWidth: implicitContentWidth + leftPadding + rightPadding
    implicitHeight: Theme.rowHeight
    leftPadding: 16 * (level + 1)
    rightPadding: 8

    background: RowFrame {
        id: frame

        place: root.RowPlace
        level: root.level
        hovered: root.hovered
        pressed: root.down

        FocusRing {
            visible: root.visualFocus
            gap: -3
            radius: 14
        }
    }
}
