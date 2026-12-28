// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// The outline of what has the focus of the keyboard. `gap` is the space between the two, and less than 0
// for a ring inside.
Rectangle {
    property real gap: 2
    property real innerRadius: 0

    anchors.fill: parent
    anchors.margins: -gap - Theme.focusWidth
    radius: innerRadius + (gap < 0 ? 0 : gap + Theme.focusWidth)
    color: "transparent"
    border.width: Theme.focusWidth
    border.color: Theme.ink
}
