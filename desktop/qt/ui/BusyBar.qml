// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick

// Something is on its way, and nobody knows for how long.
Item {
    id: root

    // Of the lower corners, for the lower edge of a box with round ones.
    property real corner: 0

    implicitHeight: 4
    clip: true

    component Track: Rectangle {
        width: root.width
        height: root.height + 2 * root.corner
        y: root.height - height
        radius: root.corner
    }

    Track { color: Theme.noticeTrack }

    // A window that moves along the track. It shows the same shape in another color.
    Item {
        id: bar

        // From 0, where it is left of the track, to 1, where it has left it.
        property real way

        x: Theme.reducedMotion ? (root.width - width) / 2 : (root.width + width) * way - width
        width: root.width * 0.42
        height: root.height
        clip: true

        Track {
            x: -bar.x
            color: Theme.nosePink
        }

        NumberAnimation on way {
            running: root.visible && !Theme.reducedMotion
            from: 0
            to: 1
            duration: 1600
            easing.type: Easing.InOutQuad
            loops: Animation.Infinite
        }
    }
}
