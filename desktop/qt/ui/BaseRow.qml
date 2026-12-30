// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A row that can be pressed. The height is fixed, so nothing that is shown in it can move the rows below.
BaseButton {
    id: root

    property int level: 0
    // Above and below the content of a row that grows with it.
    property int verticalSpace: 0

    // For the row that the user has been taken to.
    function takeFocus() {
        forceActiveFocus(Qt.OtherFocusReason);
    }

    function flash() {
        frame.flash();
    }

    Layout.fillWidth: true
    implicitWidth: implicitContentWidth + leftPadding + rightPadding
    implicitHeight: Theme.rowHeight
    leftPadding: 16 * (level + 1) + frame.border.width
    rightPadding: 8 + frame.border.width
    topPadding: frame.lineHeight + verticalSpace
    bottomPadding: verticalSpace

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
