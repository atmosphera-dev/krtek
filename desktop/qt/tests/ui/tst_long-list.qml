// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

ControlCase {
    id: test

    name: "LongList"

    ListModel {
        id: names
    }

    Component {
        id: lists

        LongList {
            width: 300
            height: 200
            model: names
            spaceAbove: 8
            spaceBelow: 20

            delegate: FocusScope {
                id: row

                required property int index
                required property string name

                width: ListView.view.width
                height: 50

                ActionButton {
                    text: row.name
                    enabled: !text.startsWith("off")
                    focus: true
                }
            }
        }
    }

    Component { id: scopes; ScopeBar { width: 300; texts: ["Entry", "Exit"]; current: 1 } }

    function init() {
        names.clear();
        for (let i = 0; i < 100; ++i)
            names.append({ name: "row " + i });
    }

    function buttons(list: Item): var {
        return parts(list, "ActionButton");
    }

    function button(list: Item, text: string): Item {
        return buttons(list).find(each => each.text === text) ?? null;
    }

    function focused(list: Item): string {
        return buttons(list).find(each => each.activeFocus)?.text ?? "";
    }

    function topOf(list: Item, text: string): real {
        return button(list, text).mapToItem(list, 0, 0).y;
    }

    function test_onlyTheRowsAroundTheVisibleOnesExist() {
        const list = make(lists);
        verify(buttons(list).length < 20);
        compare(topOf(list, "row 0"), 8);
        list.showInMiddle(50);
        fuzzyCompare(topOf(list, "row 50"), 75, 1);
        verify(button(list, "row 0") === null);
        list.goTo(20, 13);
        compare(topOf(list, "row 20"), -13);
        list.goTo(-1, 0);
        compare(topOf(list, "row 0"), 8);
    }

    function test_tellsWhereItIs() {
        const list = make(lists);
        const scrolled = spy(list, "scrolled");
        list.goTo(30, 7);
        compare(Array.from(scrolled.signalArguments[scrolled.count - 1]), [30, 7]);
        list.goTo(-1, 0);
        compare(scrolled.signalArguments[scrolled.count - 1][0], -1);
    }

    function test_showsWhatWasUnfolded() {
        const list = make(lists);
        list.showRows(3, 5);
        verify(topOf(list, "row 5") + 50 <= list.height);
        // Too many for the list: it starts with the first one.
        list.showRows(3, 12);
        compare(topOf(list, "row 3"), 0);
        list.showRows(4, 5);
        compare(topOf(list, "row 3"), 0);
    }

    function test_theKeyboardGoesThroughAllRowsInTheirOrder() {
        const list = make(lists);
        button(list, "row 0").forceActiveFocus(Qt.TabFocusReason);
        for (let i = 1; i < 30; ++i) {
            keyClick(Qt.Key_Tab);
            compare(focused(list), "row " + i);
        }
        // Rows that come later are in their place as well.
        names.insert(29, { name: "new" });
        names.move(5, 28, 1);
        keyClick(Qt.Key_Backtab);
        compare(focused(list), "new");
        keyClick(Qt.Key_Backtab);
        compare(focused(list), "row 5");
        // Scrolled away, the row with the focus is still there.
        list.goTo(90, 0);
        compare(focused(list), "row 5");
        keyClick(Qt.Key_Tab);
        compare(focused(list), "new");
        verify(topOf(list, "new") >= 0 && topOf(list, "new") < list.height);
    }

    function test_theKeyboardGoesOverManyRowsThatAreOff() {
        for (let i = 1; i <= 40; ++i)
            names.setProperty(i, "name", "off " + i);
        const list = make(lists);
        button(list, "row 0").forceActiveFocus(Qt.TabFocusReason);
        keyClick(Qt.Key_Tab);
        compare(focused(list), "row 41");
        verify(topOf(list, "row 41") >= 0 && topOf(list, "row 41") + 50 <= list.height + 1);
        keyClick(Qt.Key_Backtab);
        compare(focused(list), "row 0");
    }

    function test_theFocusGoesToTheNextRowWhenItsOwnIsRemoved() {
        const list = make(lists);
        button(list, "row 2").forceActiveFocus(Qt.TabFocusReason);
        names.setProperty(3, "name", "off");
        names.remove(2);
        tryVerify(() => focused(list) === "row 4");
        while (names.count > 1)
            names.remove(names.count - 1);
        tryVerify(() => focused(list) === "row 0");
        // With the mouse, nothing takes the focus that didn't have it.
        test.forceActiveFocus();
        names.clear();
        wait(0);
        verify(test.activeFocus || !list.activeFocus);
    }

    function test_aBarShowsOneOfItsParts() {
        const bar = make(scopes);
        const chosen = spy(bar, "chosen");
        const [entry, exit] = parts(bar, "BaseButton");
        compare([entry.checked, exit.checked], [false, true]);
        compare(entry.width, exit.width);
        mouseClick(entry);
        compare([chosen.count, chosen.signalArguments[0][0]], [1, 0]);
        // It only asks.
        verify(exit.checked);
        bar.current = 0;
        verify(entry.checked);
        exit.forceActiveFocus(Qt.TabFocusReason);
        keyClick(Qt.Key_Space);
        compare(chosen.signalArguments[1][0], 1);
    }
}
