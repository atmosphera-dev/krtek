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

    // For screen readers and the keyboard, when the page opens.
    function takeFocus() {
        (initialFocus ?? titleItem ?? root).forceActiveFocus(Qt.OtherFocusReason);
    }

    Accessible.role: Accessible.Pane
    Accessible.name: title
}
