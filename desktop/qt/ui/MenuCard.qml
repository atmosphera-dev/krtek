// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Templates as T

// The card of a menu, with its shadow. Under its item, or above it.
T.Popup {
    id: root

    property real gap: 8
    property real mostHeight: 10000
    property bool prefersAbove: false
    property real shadowBlur: 20
    property real shadowOpacity: 1
    readonly property bool above: place.above
    readonly property real room: place.room

    // Has to come before it opens, once its content is there.
    function findPlace() {
        place.measure(parent, Math.min(implicitHeight, mostHeight), gap, prefersAbove);
    }

    // Qt's item around the content is a dialog without a name for screen readers.
    Component.onCompleted: contentItem.parent.Accessible.ignored = true
    y: place.above ? -height - gap : (parent ? parent.height : 0) + gap
    height: Math.min(implicitHeight, mostHeight, place.room)
    implicitWidth: implicitContentWidth + leftPadding + rightPadding
    implicitHeight: implicitContentHeight + topPadding + bottomPadding
    margins: 0

    background: Rectangle {
        radius: Theme.radius
        color: Theme.menuPanel
        border.color: Theme.menuEdge

        SoftShadow {
            z: -1
            blur: root.shadowBlur
            opacity: root.shadowOpacity
            anchors.fill: parent
            anchors.margins: -blur
            anchors.topMargin: root.above ? -blur - 8 : -blur + 8
            anchors.bottomMargin: root.above ? -blur + 8 : -blur - 8
        }
    }

    readonly property MenuPlace place: MenuPlace {}
}
