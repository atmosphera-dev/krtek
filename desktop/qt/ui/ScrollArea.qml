// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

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
    readonly property bool overflows: flick.contentHeight > height + 1
    // The space on the right that belongs to the bar alone.
    property real gutter: 0
    // How far it stays scrolled, see `keepPlace`.
    property real heldPlace: 0

    function show(item: Item) {
        follower.show(item);
    }

    function showInMiddle(item: Item) {
        follower.showInMiddle(item);
    }

    function pageKey(key: int, modifiers: int): bool {
        return follower.pageKey(key, modifiers);
    }

    // To be called before the content gets shorter below what was just used, or the area higher. Near the end everything
    // would move down. With this there is some space at the end instead, until the user scrolls up.
    function keepPlace() {
        heldPlace = flick.contentY;
    }

    // The user has been taken to it: it is at the top, and all but it gets darker for a moment.
    function pointOut(item: Item) {
        follower.showAtTop(item);
        shade.spans = darkPlaces.beside(flick.contentItem, item);
        darkening.restart();
    }

    implicitHeight: contentHeight

    Flickable {
        id: flick

        anchors.fill: parent
        anchors.rightMargin: root.gutter
        contentWidth: width
        contentHeight: root.heldPlace > 0 ? Math.max(root.contentHeight, root.heldPlace + height) : root.contentHeight
        onContentYChanged: {
            if (root.heldPlace > contentY)
                root.heldPlace = contentY;
        }
        interactive: root.overflows
        clip: interactive
        boundsBehavior: Flickable.StopAtBounds
        T.ScrollBar.vertical: bar

        // Over the content, and scrolls with it.
        Item {
            id: shade

            objectName: "shade"
            property list<rect> spans
            property real darkness: 0

            z: 1
            visible: darkness > 0

            Repeater {
                model: shade.spans

                Rectangle {
                    required property rect modelData

                    y: modelData.y
                    width: modelData.width
                    height: modelData.height
                    color: Theme.background
                    opacity: shade.darkness
                }
            }
        }
    }

    DarkPlaces {
        id: darkPlaces
    }

    SequentialAnimation {
        id: darkening

        NumberAnimation { target: shade; property: "darkness"; from: 0; to: 0.5; duration: Theme.pointingMotion; easing.type: Easing.InOutQuad }
        PauseAnimation { duration: 1100 }
        NumberAnimation { target: shade; property: "darkness"; to: 0; duration: Theme.pointingMotion; easing.type: Easing.InOutQuad }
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
