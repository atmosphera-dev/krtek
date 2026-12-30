// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Templates as T

// Scrolls what is in it, which has to be as wide as `viewWidth`. The bar lies over the right edge of the
// content, or beside it. The focus of the keyboard is always in view.
Item {
    id: root

    default property alias content: flick.flickableData
    property alias contentY: flick.contentY
    property real contentHeight: flick.contentItem.childrenRect.height
    readonly property real viewWidth: flick.width
    // A single pixel is only space under the last line.
    readonly property bool overflows: contentHeight > height + 1
    // The space on the right that belongs to the bar alone.
    property real gutter: 0

    function show(item: Item) {
        follower.show(item);
    }

    function showInMiddle(item: Item) {
        follower.showInMiddle(item);
    }

    // The user has been taken to it: it is at the top, and all but it gets darker for a moment.
    function pointOut(item: Item) {
        follower.showAtTop(item);
        const place = item.mapToItem(flick.contentItem, 0, 0);
        shade.gapTop = place.y;
        shade.gapBottom = place.y + item.height;
        darkening.restart();
    }

    implicitHeight: contentHeight

    Flickable {
        id: flick

        anchors.fill: parent
        anchors.rightMargin: root.gutter
        contentWidth: width
        contentHeight: root.contentHeight
        interactive: root.overflows
        clip: interactive
        boundsBehavior: Flickable.StopAtBounds
        T.ScrollBar.vertical: bar
    }

    // Over everything but the place that the user has been taken to.
    Item {
        id: shade

        objectName: "shade"
        // Where that place is in the content.
        property real gapTop: 0
        property real gapBottom: 0
        property real darkness: 0

        anchors.fill: flick
        clip: true
        visible: darkness > 0

        Rectangle {
            anchors.top: parent.top
            width: parent.width
            color: Theme.background
            opacity: shade.darkness
            height: shade.gapTop - flick.contentY
        }

        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            color: Theme.background
            opacity: shade.darkness
            height: parent.height - (shade.gapBottom - flick.contentY)
        }
    }

    SequentialAnimation {
        id: darkening

        NumberAnimation { target: shade; property: "darkness"; from: 0; to: 0.5; duration: 140; easing.type: Easing.InOutQuad }
        PauseAnimation { duration: 1100 }
        NumberAnimation { target: shade; property: "darkness"; to: 0; duration: 140; easing.type: Easing.InOutQuad }
    }

    ScrollBar {
        id: bar

        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.right: parent.right
        visible: root.overflows
    }

    FocusFollower {
        id: follower

        view: flick
    }
}
