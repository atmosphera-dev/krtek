// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// How much of something is done, from 0 to 1.
Rectangle {
    id: root

    required property real progress
    required property string description

    Layout.fillWidth: true
    implicitWidth: 100
    implicitHeight: 8
    radius: 4
    color: Theme.progressTrack
    Accessible.role: Accessible.ProgressBar
    Accessible.name: description
    Accessible.description: Math.round(progress * 100) + "%"

    Rectangle {
        width: parent.width * Math.min(Math.max(root.progress, 0), 1)
        height: parent.height
        radius: parent.radius
        color: Theme.ink

        Behavior on width { NumberAnimation { duration: Theme.reducedMotion ? 0 : 200; easing.type: Easing.OutQuad } }
    }
}
