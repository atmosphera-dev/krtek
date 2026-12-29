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
    // Something else of the same row is on this side.
    property bool continuesLeft: false
    property bool continuesRight: false

    // The line is a part of the row, so what is in the row starts below it.
    readonly property int lineHeight: place.first || place.outlined ? 0 : 1
    readonly property int corner: Theme.radius - (place.outlined ? 0 : 1)

    // The user has asked for this row on another page.
    function flash() {
        flashing.restart();
    }

    color: level === 0 ? (pressed ? Theme.edge : hovered ? Theme.menuPanel : Theme.panel)
        : pressed ? Theme.optionPressed
        : hovered ? Theme.optionHover
        : level === 1 ? Theme.edge
        : level === 2 ? Theme.menuPanel
        : Theme.panel
    border.width: place.outlined ? 1 : 0
    border.color: Theme.edge
    topLeftRadius: place.first && !continuesLeft ? corner : 0
    topRightRadius: place.first && !continuesRight ? corner : 0
    bottomLeftRadius: place.last && !continuesLeft ? corner : 0
    bottomRightRadius: place.last && !continuesRight ? corner : 0

    Rectangle {
        anchors.top: parent.top
        width: parent.width
        height: root.lineHeight
        color: Theme.edge
    }

    Rectangle {
        id: light

        anchors.fill: parent
        topLeftRadius: root.topLeftRadius
        topRightRadius: root.topRightRadius
        bottomLeftRadius: root.bottomLeftRadius
        bottomRightRadius: root.bottomRightRadius
        color: Theme.optionPressed
        opacity: 0

        SequentialAnimation {
            id: flashing

            PauseAnimation { duration: 450 }
            SequentialAnimation {
                loops: 2
                NumberAnimation { target: light; property: "opacity"; to: 1; duration: 200; easing.type: Easing.InOutQuad }
                NumberAnimation { target: light; property: "opacity"; to: 0; duration: 200; easing.type: Easing.InOutQuad }
            }
        }
    }
}
