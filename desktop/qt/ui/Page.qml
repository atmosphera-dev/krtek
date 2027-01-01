// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// What the window has to know about a page, whatever is on it.
FocusScope {
    id: root

    required property string title
    // What scrolls, if anything does. The window brings the user back to where they were.
    property ScrollArea scrollArea: null
    // Reads the title to screen readers. A page without one gets the focus itself.
    property Item titleItem: null
    // For a page where the user types first.
    property Item initialFocus: null

    // Read to screen readers each time it changes while the page is open.
    property string announcement: ""

    onAnnouncementChanged: {
        if (isOpen && announcement !== "")
            Accessible.announce(announcement);
    }

    property bool isOpen: false
    Component.onCompleted: isOpen = true

    // The rows that another page can lead to, by name. Each has `takeFocus()` and `flash()`.
    property var places: ({})
    // For a long list: what is in the middle of the page when it opens. The rows must not grow with their text,
    // because nothing has its width by then.
    property Item middleItem: null
    // Where the user has been taken to, once.
    property var shownPlace: null

    // Scrolls there before the page is seen. `wasScrolled`: the user comes back, and is where they were.
    function goTo(name: string, wasScrolled: bool) {
        shownPlace = places[name] ?? null;
        if (shownPlace && scrollArea) {
            // The page slides in meanwhile.
            shownPlace.flash();
            scrollArea.pointOut(shownPlace);
        }
        else if (middleItem && scrollArea && !wasScrolled)
            scrollArea.showInMiddle(middleItem);
    }

    // For screen readers and the keyboard, when the page opens.
    function takeFocus() {
        if (shownPlace) {
            shownPlace.takeFocus();
            shownPlace = null;
            // Nothing there takes the focus while all of it is off.
            if (activeFocus)
                return;
        }
        (initialFocus ?? titleItem ?? root).forceActiveFocus(Qt.OtherFocusReason);
    }

    Accessible.role: Accessible.Pane
    Accessible.name: title
}
