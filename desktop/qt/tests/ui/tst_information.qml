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

    // There is as much space around a short text as around a long one, and the card is in the middle.
    function test_isAsHighAsItsText() {
        const {dialog} = make(dialogs);
        const heights = [];
        const spaces = [];
        for (const texts of [["Only."], ["First.", "Second."], ["First.", "Second.", "Long text. ".repeat(30)]]) {
            dialog.texts = texts;
            dialog.shown = true;
            tryVerify(() => dialog.opened);
            waitForRendering(dialog.contentItem);
            const panel = dialog.contentItem;
            const [scroll] = shownParts(panel, "ScrollArea");
            const [button] = shownParts(panel, "ActionButton");
            const lines = shownParts(panel, "MarkedText");
            const last = lines[lines.length - 1];
            verify(!scroll.overflows);
            const above = shownParts(panel, "Icon")[0].mapToItem(panel, 0, 0).y;
            const between = button.mapToItem(panel, 0, 0).y - last.mapToItem(panel, 0, last.height).y;
            const below = panel.height - button.mapToItem(panel, 0, button.height).y;
            spaces.push([Math.round(above), Math.round(between), Math.round(below)].join());
            heights.push(dialog.height);
            compare(dialog.topPadding, dialog.bottomPadding);
            fuzzyCompare(dialog.y + dialog.height / 2, dialog.parent.height / 2, 0.51);
            fuzzyCompare(dialog.x + dialog.width / 2, dialog.parent.width / 2, 0.51);
            dialog.shown = false;
            tryVerify(() => !dialog.visible);
        }
        compare(spaces, Array(3).fill("0,22,0"));
        verify(heights[1] < heights[2]);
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
        verify(!scroll.overflows);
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
