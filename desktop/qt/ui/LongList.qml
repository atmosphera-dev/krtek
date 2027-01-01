// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Templates as T

// A list of any length. Only the rows on the screen and a few around them exist. A row has `index`, and the
// keyboard goes through all of them.
Item {
    id: root

    property alias model: flick.model
    property alias delegate: flick.delegate
    // Above the first row and below the last one.
    property int spaceAbove: 0
    property int spaceBelow: 0

    // The user or the page has scrolled. `row` is the first one that is seen, and `hidden` is how much of it is
    // above the list.
    signal scrolled(row: int, hidden: real)

    // Scrolls to where `scrolled` was. -1: to the start.
    function goTo(row: int, hidden: real) {
        keeper.layOut();
        if (row < 0) {
            flick.positionViewAtBeginning();
            return;
        }
        flick.positionViewAtIndex(row, ListView.Beginning);
        flick.contentY += hidden;
        flick.returnToBounds();
    }

    function showInMiddle(row: int) {
        keeper.layOut();
        flick.positionViewAtIndex(row, ListView.Center);
    }

    // As much as fits, from the first one on.
    function showRows(first: int, last: int) {
        keeper.layOut();
        flick.positionViewAtIndex(last, ListView.Contain);
        flick.positionViewAtIndex(first, ListView.Contain);
    }

    ListView {
        id: flick

        // The row of the keyboard stays alive when it is scrolled away.
        currentIndex: -1
        anchors.fill: parent
        boundsBehavior: Flickable.StopAtBounds
        interactive: contentHeight > height + 1
        clip: true
        keyNavigationEnabled: false
        highlightFollowsCurrentItem: false
        displayMarginBeginning: 120
        displayMarginEnd: 120
        header: Item { implicitHeight: root.spaceAbove }
        footer: Item { implicitHeight: root.spaceBelow }
        T.ScrollBar.vertical: bar
        onContentYChanged: {
            const row = flick.indexAt(1, flick.contentY);
            if (row >= 0)
                root.scrolled(row, flick.contentY - flick.itemAtIndex(row).y);
            else if (flick.atYBeginning)
                root.scrolled(-1, 0);
        }
    }

    ScrollBar {
        id: bar

        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.right: parent.right
        visible: flick.interactive
    }

    FocusFollower {
        view: flick
    }

    ListKeeper {
        id: keeper

        list: flick
    }
}
