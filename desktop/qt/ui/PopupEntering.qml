// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// How a dialog or a menu comes.
Transition {
    id: root

    property int duration: Theme.dialogMotion

    NumberAnimation {
        property: "opacity"
        from: 0
        to: 1
        duration: root.duration
        easing: Theme.curves.ease
    }

    NumberAnimation {
        property: "scale"
        from: 0.9
        to: 1
        duration: root.duration
        easing: Theme.curves.ease
    }
}
