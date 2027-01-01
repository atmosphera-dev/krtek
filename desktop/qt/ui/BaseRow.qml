// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A row that can be pressed. The height is fixed, so nothing that is shown in it can move the rows below. That
// is right for the state of a connection. With `wraps` the row grows with its text, for the name of a setting.
BaseButton {
    id: root

    property int level: 0
    property bool wraps: false
    // Above and below the content of a row that grows with it.
    property int verticalSpace: wraps ? 6 : 0

    // For the row that the user has been taken to.
    function takeFocus() {
        forceActiveFocus(Qt.OtherFocusReason);
    }

    function flash() {
        frame.flash();
    }

    Layout.fillWidth: true
    implicitWidth: implicitContentWidth + leftPadding + rightPadding
    implicitHeight: wraps ? Math.max(Theme.rowHeight, implicitContentHeight + topPadding + bottomPadding) : Theme.rowHeight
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
