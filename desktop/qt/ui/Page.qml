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

    // The rows that another page can lead to, by name. Each has `reveal()`.
    property var places: ({})
    // Where the user has been taken to, once.
    property var shownPlace: null

    // Scrolls there before the page is seen.
    function goTo(name: string) {
        shownPlace = places[name] ?? null;
        if (shownPlace && scrollArea)
            scrollArea.show(shownPlace);
    }

    // For screen readers and the keyboard, when the page opens.
    function takeFocus() {
        if (shownPlace) {
            shownPlace.reveal();
            shownPlace = null;
            return;
        }
        (initialFocus ?? titleItem ?? root).forceActiveFocus(Qt.OtherFocusReason);
    }

    Accessible.role: Accessible.Pane
    Accessible.name: title
}
