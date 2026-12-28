// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// What is behind a row: its color, its corners, and the line above it or the outline around it.
Rectangle {
    id: root

    required property RowPlace place
    // 0 is a row of its own, 1 and more an option that belongs to one.
    property int level: 0
    property bool hovered: false
    property bool pressed: false

    readonly property int corner: Theme.radius - (place.outlined ? 0 : 1)

    color: level === 0 ? (pressed ? Theme.edge : hovered ? Theme.menuPanel : Theme.panel)
        : pressed ? Theme.optionPressed
        : hovered ? Theme.optionHover
        : level === 1 ? Theme.edge
        : level === 2 ? Theme.menuPanel
        : Theme.panel
    border.width: place.outlined ? 1 : 0
    border.color: Theme.edge
    topLeftRadius: place.first ? corner : 0
    topRightRadius: topLeftRadius
    bottomLeftRadius: place.last ? corner : 0
    bottomRightRadius: bottomLeftRadius

    Rectangle {
        anchors.top: parent.top
        width: parent.width
        height: 1
        color: Theme.edge
        visible: !root.place.first && !root.place.outlined
    }
}
