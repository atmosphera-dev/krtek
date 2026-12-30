// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import Krtek.Ui

// The right column. While a page opens, it and the one that leaves slide past each other. Nothing outside
// of the column moves.
Item {
    id: root

    required property PageStack pages
    // Of the slide, from 0 to 1.
    property real progress: 1
    readonly property bool sliding: motion.running

    objectName: "page-host"
    clip: true

    function openTopPage() {
        const slot = slots.itemAt(slots.count - 1) as PageSlot;
        slot.page.takeFocus();
        announcer.text = Tr.now.text("accessibility", "%(title)s, View loaded", { title: slot.page.title });
    }

    Connections {
        target: root.pages

        function onSlideStarted() {
            // The page that leaves would still get the keys.
            root.forceActiveFocus();
            motion.restart();
        }

        function onSettled() {
            root.openTopPage();
        }
    }

    Announcer {
        id: announcer
    }

    NumberAnimation {
        id: motion

        target: root
        property: "progress"
        from: 0
        to: 1
        duration: Theme.pageMotion
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Theme.easeInOut
        onFinished: root.pages.finishSlide()
    }

    component PageSlot: Loader {
        id: slot

        required property var pageId
        required property url file
        required property QtObject controller
        // Undefined for a page that the user has not scrolled before.
        required property var scrollPosition
        required property string place
        required property pageSlide slide
        readonly property Page page: item as Page

        width: root.width
        height: root.height

        // The page that leaves must not be seen through the one that comes.
        Rectangle {
            anchors.fill: parent
            z: -1
            color: Theme.background
        }

        x: width * (slide.from.x + (slide.to.x - slide.from.x) * root.progress)
        y: height * (slide.from.y + (slide.to.y - slide.from.y) * root.progress)
        z: slide.inFront ? 1 : 0
        Component.onCompleted: setSource(file, { controller: controller })
        onLoaded: {
            const isKnown = scrollPosition !== undefined;
            if (page.scrollArea && isKnown)
                page.scrollArea.contentY = scrollPosition;
            page.goTo(place, isKnown);
        }

        Connections {
            target: slot.page?.scrollArea ?? null

            function onContentYChanged() {
                root.pages.rememberScrollPosition(slot.pageId, slot.page.scrollArea.contentY);
            }
        }
    }

    Repeater {
        id: slots

        model: root.pages

        PageSlot {}
    }

    // Pages on their way can't be used.
    MouseArea {
        anchors.fill: parent
        z: 2
        visible: root.sliding
        hoverEnabled: true
        preventStealing: true
        onWheel: wheel => wheel.accepted = true
    }
}
