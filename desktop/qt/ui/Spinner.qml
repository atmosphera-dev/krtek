// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// Turns while something is on its way. What that is, is said in a text next to it.
Icon {
    id: root

    glyph: "spinner"
    size: 24
    color: Theme.ink
    smooth: true

    RotationAnimation on rotation {
        running: root.visible && !Theme.reducedMotion
        from: 0
        to: 360
        duration: 600
        loops: Animation.Infinite
    }
}
