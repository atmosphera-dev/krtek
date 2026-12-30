// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// How a dialog or a menu goes, from wherever it is.
Transition {
    id: root

    property int duration: Theme.dialogMotion

    NumberAnimation {
        property: "opacity"
        to: 0
        duration: root.duration
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Theme.ease
    }

    NumberAnimation {
        property: "scale"
        to: 0.9
        duration: root.duration
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Theme.ease
    }
}
