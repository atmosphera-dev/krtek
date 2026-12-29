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
