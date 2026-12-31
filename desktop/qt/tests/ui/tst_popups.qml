// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtTest
import Krtek.Ui

ControlCase {
    id: test

    name: "Popups"

    readonly property var paths: [
        { value: "tunnel", text: "Through WireGuard", help: "Help" },
        { value: "local", text: "Over the local network" },
        { value: "direct", text: "Directly" }
    ]

    Component {
        id: dropdowns

        Flickable {
            property alias dropdown: dropdown
            property alias other: other
            width: 300
            height: 600

            Dropdown { id: dropdown; width: 300; label: "Connection"; options: test.paths; value: "local"; placeholder: "Choose" }
            ActionButton { id: other; y: 400; width: 300; text: "Other" }
        }
    }

    Component {
        id: menus

        Item {
            property alias button: button
            property alias menu: menu
            property alias edit: edit
            property alias remove: remove
            width: 300
            height: 600

            IconButton { id: button; x: 250; iconName: "more-vert"; text: "More"; onClicked: menu.openFor(button, visualFocus) }
            Menu {
                id: menu
                MenuTitle { text: "List" }
                MenuOption { id: edit; text: "Edit" }
                MenuOption { text: "Not now"; enabled: false }
                MenuDivider {}
                MenuOption { id: remove; text: "Remove" }
            }
        }
    }

    Component {
        id: longMenus

        Item {
            property alias button: button
            property alias menu: menu
            width: 300
            height: 600

            IconButton { id: button; x: 250; iconName: "more-vert"; text: "More"; onClicked: menu.openFor(button, visualFocus) }
            Menu {
                id: menu
                Repeater { model: 30; MenuOption { required property int index; text: "Option " + index } }
            }
        }
    }

    Component {
        id: dialogs

        Item {
            property alias opener: opener
            property alias dialog: dialog
            width: 400
            height: 600

            ActionButton { id: opener; width: 300; text: "Open"; onClicked: dialog.shown = true }
            ConfirmDialog {
                id: dialog
                shown: false
                title: "Discard changes?"
                text: "They are lost then."
                cancelText: "Keep editing"
                confirmText: "Discard"
            }
        }
    }

    Component { id: scopes; FocusScope { width: 200; height: 60 } }
    Component { id: buttons; ActionButton { width: 200; text: "Next" } }
    Component {
        id: scrollArea

        ScrollArea {
            width: 300
            height: 200

            ColumnLayout {
                width: parent.width
                Repeater { model: 10; ActionButton { required property int index; text: "Button " + index } }
            }
        }
    }

    Component {
        id: fieldArea

        ScrollArea {
            width: 300
            height: 200

            ColumnLayout {
                width: parent.width
                Repeater { model: 6; OutlinedField { required property int index; label: "Field " + index } }
            }
        }
    }

    // A popup is not inside of its owner, but over the window.
    function overlayItems(type) {
        let root = test;
        while (root.parent)
            root = root.parent;
        return shownParts(root, type);
    }

    function optionsOf(dropdown) {
        return overlayItems("ListView")[0]?.contentItem.children ?? [];
    }

    function menuOf(owner) {
        return owner.data.find(child => child.toString().startsWith("MenuCard") || child.toString().startsWith("Menu"));
    }

    function test_aDropdownIsUsedWithTheKeyboard() {
        const { dropdown } = make(dropdowns);
        const chosen = spy(dropdown, "chosen");
        compare(dropdown.Accessible.description, "Over the local network");
        dropdown.forceActiveFocus(Qt.TabFocusReason);
        for (const key of [Qt.Key_Down, Qt.Key_Up, Qt.Key_Return, Qt.Key_Space]) {
            keyClick(key);
            verify(dropdown.open);
            verify(dropdown.activeFocus);
            keyClick(Qt.Key_Escape);
            verify(!dropdown.open);
        }
        compare(chosen.count, 0);
        keyClick(Qt.Key_Return);
        keyClick(Qt.Key_Down);
        keyClick(Qt.Key_Down);
        keyClick(Qt.Key_Return);
        compare(chosen.signalArguments[0][0], "direct");
        verify(!dropdown.open);
        // It only asks.
        compare(dropdown.Accessible.description, "Over the local network");
        dropdown.value = "direct";
        compare(dropdown.Accessible.description, "Directly");
        keyClick(Qt.Key_Space);
        keyClick(Qt.Key_Home);
        keyClick(Qt.Key_Space);
        compare(chosen.signalArguments[1][0], "tunnel");
        dropdown.value = "gone";
        compare(dropdown.Accessible.description, "Choose");
    }

    function test_aDropdownIsUsedWithTheMouse() {
        const { dropdown, other } = make(dropdowns);
        const chosen = spy(dropdown, "chosen");
        mouseClick(dropdown);
        verify(dropdown.open);
        const card = menuOf(dropdown);
        tryVerify(() => card.opened);
        const option = card.contentItem.itemAtIndex(2);
        mouseMove(option, 20, 20);
        tryVerify(() => Qt.colorEqual(option.color, Theme.menuEdge));
        mouseClick(option);
        compare(chosen.signalArguments[0][0], "direct");
        verify(dropdown.activeFocus);
        mouseClick(dropdown);
        verify(dropdown.open);
        mouseClick(dropdown);
        verify(!dropdown.open);
        mouseClick(dropdown);
        keyClick(Qt.Key_Tab);
        verify(!dropdown.open && other.activeFocus);
    }

    // Qt tells what is under the pointer again with new pictures, also when nobody has moved it.
    function test_aPointerThatRestsDoesNotChoose() {
        const { dropdown } = make(dropdowns);
        const chosen = spy(dropdown, "chosen");
        const card = menuOf(dropdown);
        dropdown.forceActiveFocus(Qt.TabFocusReason);
        keyClick(Qt.Key_Return);
        tryVerify(() => card.opened);
        waitForRendering(card.contentItem);
        const first = middle(card.contentItem.itemAtIndex(0));
        keyClick(Qt.Key_Escape);
        tryVerify(() => !card.visible);
        mouseMove(test, first.x, first.y);
        // Where the menu opens now.
        keyClick(Qt.Key_Return);
        tryVerify(() => card.opened);
        wait(50); // for some pictures
        keyClick(Qt.Key_End);
        wait(50);
        keyClick(Qt.Key_Return);
        compare(chosen.count, 1);
        compare(chosen.signalArguments[0][0], "direct");
        // Once it moves, it counts again.
        keyClick(Qt.Key_Return);
        keyClick(Qt.Key_End);
        mouseMove(test, first.x + 3, first.y);
        const option = card.contentItem.itemAtIndex(0);
        tryVerify(() => Qt.colorEqual(option.color, Theme.menuEdge));
        keyClick(Qt.Key_Return);
        compare(chosen.signalArguments[1][0], "tunnel");
    }

    // Nothing waits here for a menu or a dialog to have come in.
    function test_aKeyRightAfterOpeningIsNotLost() {
        const { dropdown } = make(dropdowns);
        const chosen = spy(dropdown, "chosen");
        dropdown.forceActiveFocus(Qt.TabFocusReason);
        const { button, remove } = make(menus);
        const removed = spy(remove, "triggered");
        const { opener, dialog } = make(dialogs);
        const confirmed = spy(dialog, "confirmed");
        for (let i = 1; i <= 3; ++i) {
            dropdown.forceActiveFocus(Qt.TabFocusReason);
            keyClick(Qt.Key_Return);
            keyClick(Qt.Key_End);
            keyClick(Qt.Key_Return);
            compare(chosen.count, i);
            compare(chosen.signalArguments[i - 1][0], "direct");
            button.forceActiveFocus(Qt.TabFocusReason);
            keyClick(Qt.Key_Return);
            keyClick(Qt.Key_End);
            keyClick(Qt.Key_Return);
            tryCompare(removed, "count", i);
            opener.forceActiveFocus(Qt.TabFocusReason);
            keyClick(Qt.Key_Return);
            keyClick(Qt.Key_Tab);
            keyClick(Qt.Key_Return);
            compare(confirmed.count, i);
            dialog.shown = false;
            tryVerify(() => !dialog.visible);
        }
    }

    function test_theMenuOfADropdownOpensWhereItFits() {
        const { dropdown } = make(dropdowns);
        const card = menuOf(dropdown);
        dropdown.forceActiveFocus();
        keyClick(Qt.Key_Down);
        verify(card.y > 0);
        const natural = card.height;
        keyClick(Qt.Key_Escape);
        tryVerify(() => !card.visible);
        dropdown.y = 540;
        keyClick(Qt.Key_Down);
        verify(card.y < 0);
        compare(card.height, natural);
        compare(card.y + card.height, -8);
        keyClick(Qt.Key_Escape);
        tryVerify(() => !card.visible);
        // In a part of the page that is too low for it, it scrolls.
        dropdown.parent.parent.height = 200;
        dropdown.y = 20;
        keyClick(Qt.Key_Down);
        verify(card.height < natural);
        compare(card.y + card.height + 8, 180);
        keyClick(Qt.Key_End);
        const list = card.contentItem;
        tryVerify(() => Math.abs(list.contentY + list.height - list.contentHeight) < 1);
        // Opened again, it shows the option that is chosen.
        keyClick(Qt.Key_Escape);
        tryVerify(() => !card.visible);
        dropdown.value = "tunnel";
        verify(list.contentY > 0);
        keyClick(Qt.Key_Down);
        tryVerify(() => card.opened);
        compare(list.contentY, 0);
    }

    function test_aMenuIsUsedWithTheKeyboard() {
        const { button, menu, edit, remove } = make(menus);
        const [edited, removed] = [spy(edit, "triggered"), spy(remove, "triggered")];
        button.forceActiveFocus(Qt.TabFocusReason);
        keyClick(Qt.Key_Return);
        tryVerify(() => menu.opened);
        verify(edit.activeFocus && ringOf(edit).visible);
        keyClick(Qt.Key_Down);
        verify(remove.activeFocus, "what is off is skipped");
        keyClick(Qt.Key_Down);
        verify(edit.activeFocus);
        keyClick(Qt.Key_End);
        keyClick(Qt.Key_Tab);
        verify(edit.activeFocus, "Tab stays in the menu");
        keyClick(Qt.Key_Escape);
        tryVerify(() => !menu.visible);
        verify(button.activeFocus && ringOf(button).visible);
        compare(edited.count, 0);
        keyClick(Qt.Key_Return);
        tryVerify(() => menu.opened);
        keyClick(Qt.Key_Up);
        keyClick(Qt.Key_Return);
        tryCompare(removed, "count", 1);
        verify(!menu.visible && button.activeFocus);
        compare(edited.count, 0);
    }

    function test_aMenuIsUsedWithTheMouse() {
        const { button, menu, edit } = make(menus);
        const edited = spy(edit, "triggered");
        mouseClick(button);
        tryVerify(() => menu.opened);
        verify(!ringOf(edit).visible);
        // Under the button, to the left of its middle.
        const corner = menu.contentItem.mapToItem(button, menu.contentItem.width + 1, -9);
        compare([corner.x, corner.y], [12, 28]);
        mouseClick(test, 5, 500);
        tryVerify(() => !menu.visible);
        compare(edited.count, 0);
        mouseClick(button);
        tryVerify(() => menu.opened);
        mouseClick(edit);
        tryCompare(edited, "count", 1);
    }

    function test_theFocusStaysInViewInALongMenu() {
        const { button, menu } = make(longMenus);
        button.forceActiveFocus(Qt.TabFocusReason);
        keyClick(Qt.Key_Return);
        tryVerify(() => menu.opened);
        const view = menu.contentItem;
        const options = parts(view, "MenuOption");
        verify(view.contentHeight > view.height);
        keyClick(Qt.Key_End);
        verify(options[29].activeFocus);
        verifyInside(options[29], view);
        for (const key of [Qt.Key_Up, Qt.Key_Home, Qt.Key_Down]) {
            keyClick(key);
            verifyInside(options.find(option => option.activeFocus), view);
        }
    }

    function test_aDialogKeepsTheFocus() {
        const { opener, dialog } = make(dialogs);
        const [cancelled, confirmed] = [spy(dialog, "cancelRequested"), spy(dialog, "confirmed")];
        opener.forceActiveFocus(Qt.TabFocusReason);
        keyClick(Qt.Key_Return);
        tryVerify(() => dialog.opened);
        const [keep, discard] = parts(dialog.contentItem, "ActionButton");
        compare([keep.text, discard.text], ["Keep editing", "Discard"]);
        verify(keep.activeFocus, "the answer that changes nothing");
        verify(ringOf(keep).visible, "who has used the keyboard sees where it is");
        keyClick(Qt.Key_Tab);
        verify(discard.activeFocus);
        keyClick(Qt.Key_Tab);
        verify(keep.activeFocus, "the focus stays in the dialog");
        keyClick(Qt.Key_Backtab);
        keyClick(Qt.Key_Return);
        compare([cancelled.count, confirmed.count], [0, 1]);
        verify(dialog.opened, "it only asks");
        dialog.shown = false;
        tryVerify(() => !dialog.visible);
        verify(opener.activeFocus && ringOf(opener).visible);
        compare(cancelled.count, 0);
        test.forceActiveFocus();
        mouseClick(opener);
        tryVerify(() => dialog.opened);
        verify(keep.activeFocus && !ringOf(keep).visible);
    }

    function test_theFocusStaysWhereAControlWasThatIsGone() {
        const { opener, dialog } = make(dialogs);
        const place = make(scopes);
        opener.parent = place;
        opener.forceActiveFocus(Qt.TabFocusReason);
        keyClick(Qt.Key_Return);
        tryVerify(() => dialog.opened);
        opener.enabled = false;
        dialog.shown = false;
        tryVerify(() => !dialog.visible);
        verify(place.activeFocus);
    }

    function test_theFocusGoesElsewhereWhenItsPlaceIsGone() {
        const { opener, dialog } = make(dialogs);
        const next = make(buttons, { y: 300 });
        opener.forceActiveFocus(Qt.TabFocusReason);
        keyClick(Qt.Key_Return);
        tryVerify(() => dialog.opened);
        dialog.focusReturn.giveTo(next);
        verify(!next.activeFocus, "not while the dialog is open");
        opener.visible = false;
        dialog.shown = false;
        tryVerify(() => !dialog.visible);
        verify(next.activeFocus && ringOf(next).visible);
        // After it has closed, right away.
        opener.visible = true;
        dialog.focusReturn.giveTo(opener);
        verify(opener.activeFocus);
    }

    function test_escapeAndAClickOutsideCancel_data() {
        return [
            { tag: "Escape", leave: () => keyClick(Qt.Key_Escape) },
            { tag: "outside", leave: () => mouseClick(test, 5, 5) }
        ];
    }

    function test_escapeAndAClickOutsideCancel(data) {
        const { opener, dialog } = make(dialogs);
        const [cancelled, confirmed] = [spy(dialog, "cancelRequested"), spy(dialog, "confirmed")];
        dialog.shown = true;
        tryVerify(() => dialog.opened);
        data.leave();
        compare([cancelled.count, confirmed.count], [1, 0]);
        // Nobody has closed it, so it comes back.
        tryVerify(() => dialog.opened);
        cancelled.target.cancelRequested.connect(() => dialog.shown = false);
        data.leave();
        tryVerify(() => !dialog.visible);
        compare(cancelled.count, 2);
        wait(50);
        verify(!dialog.visible);
        dialog.shown = true;
        tryVerify(() => dialog.opened);
    }

    function test_anErrorTakesThePlaceOfTheText() {
        const { dialog } = make(dialogs);
        dialog.shown = true;
        tryVerify(() => dialog.opened);
        const message = parts(dialog.contentItem, "DialogText")[0];
        const button = parts(dialog.contentItem, "ActionButton")[0];
        const place = middle(button);
        dialog.errorText = "That did not work.";
        waitForRendering(button);
        compare(message.text, "That did not work.");
        compare(message.Accessible.role, Accessible.AlertMessage);
        compare(middle(button), place);
        // Centered, and never larger than the window.
        compare(dialog.width, 368);
        fuzzyCompare(dialog.y + dialog.height / 2, 300, 1);
        dialog.text = "";
        dialog.errorText = "Long. ".repeat(1000);
        tryVerify(() => dialog.height === 568);
        verifyInside(button, dialog.contentItem);
    }

    function test_theFocusStaysInView() {
        const area = make(scrollArea);
        const buttons = parts(area, "ActionButton");
        const bar = parts(area, "ScrollBar")[0];
        verify(bar.visible);
        buttons[0].forceActiveFocus(Qt.TabFocusReason);
        compare(area.contentY, 0);
        for (let i = 1; i < 10; ++i) {
            keyClick(Qt.Key_Tab);
            verify(buttons[i].activeFocus);
            verifyInside(buttons[i], area);
        }
        verify(area.contentY > 0);
        for (let i = 8; i >= 0; --i)
            keyClick(Qt.Key_Backtab);
        verifyInside(buttons[0], area);
        area.height = 1000;
        verify(!bar.visible);
        compare(bar.implicitWidth, 16);
    }

    // All of it, and not only the line with its text.
    function test_aFieldWithTheFocusStaysInView() {
        const area = make(fieldArea);
        const inputs = parts(area, "FieldInput");
        inputs[0].forceActiveFocus(Qt.TabFocusReason);
        for (let i = 1; i < 6; ++i) {
            keyClick(Qt.Key_Tab);
            verify(inputs[i].activeFocus);
            verifyInside(inputs[i], area);
        }
        verify(area.contentY > 0);
        for (let i = 4; i >= 0; --i) {
            keyClick(Qt.Key_Backtab);
            verifyInside(inputs[i], area);
        }
    }
}
