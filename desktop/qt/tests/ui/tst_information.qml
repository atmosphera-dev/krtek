// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtTest
import Krtek.Ui

ControlCase {
    id: test
    name: "Information"

    Component {
        id: dialogs

        Item {
            property alias dialog: dialog
            property alias opener: opener
            ActionButton {
                id: opener
                text: "Explain"
                onClicked: dialog.shown = true
            }
            InfoDialog {
                id: dialog
                shown: false
                subject: "lock"
                texts: ["First.", "Important.", "More."]
                important: 1
                onCancelRequested: shown = false
            }
        }
    }

    function test_keyboardAndSpokenText() {
        const {opener, dialog} = make(dialogs);
        opener.forceActiveFocus(Qt.TabFocusReason);
        keyClick(Qt.Key_Return);
        tryVerify(() => dialog.opened);
        const panel = dialog.contentItem;
        compare(panel.Accessible.role, Accessible.Dialog);
        compare(panel.Accessible.name, "First. Important. More.");
        const [button] = shownParts(panel, "ActionButton");
        verify(button.activeFocus);
        compare(helper.role(button), Accessible.Button);
        compare(button.Accessible.name, "Got it!");
        const [icon] = shownParts(panel, "Icon");
        const [lead, warning, detail] = shownParts(panel, "MarkedText");
        verify(middle(icon).x < middle(lead).x);
        compare(lead.Accessible.name, "First.");
        compare(warning.look, Theme.strongDialogText);
        compare(detail.look, Theme.dialogText);
        const [scroll] = shownParts(panel, "ScrollArea");
        const height = dialog.height;
        dialog.preferredBodyHeight = 800;
        tryVerify(() => dialog.height > height);
        verify(!scroll.overflows, "the reserved space is not scrollable");
        dialog.texts = ["First.", "Long text. ".repeat(300)];
        tryVerify(() => scroll.overflows);
        verifyInside(button, panel);
        const bottom = middle(button).y;
        scroll.contentY = scroll.contentHeight - scroll.height;
        compare(middle(button).y, bottom);
        keyClick(Qt.Key_Escape);
        tryVerify(() => !dialog.visible);
        verify(opener.activeFocus);
        dialog.texts = ["Only."];
        keyClick(Qt.Key_Return);
        tryVerify(() => dialog.opened);
        fuzzyCompare(middle(icon).x, middle(lead).x, 0.51);
        verify(middle(icon).y < middle(lead).y);
        keyClick(Qt.Key_Return);
        tryVerify(() => !dialog.visible);
        verify(opener.activeFocus);
    }
}
