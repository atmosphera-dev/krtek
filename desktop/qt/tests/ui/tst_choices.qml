// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtTest
import Krtek.Ui

ControlCase {
    id: test

    name: "Choices"

    Component {
        id: choiceGroup

        ChoiceGroup {
            width: 360
            label: "Conditions"
            value: "all"
            choices: [
                { value: "none", title: "Always on" },
                { value: "all", title: "On chosen networks", help: "A help" },
                { value: "off", title: "Never" }
            ]
        }
    }

    Component {
        id: stacks

        ColumnLayout {
            id: page

            property string value: "split"
            property alias stack: stack
            property alias first: first
            property alias split: split
            property alias off: off
            property alias input: input
            property alias after: after
            width: 360

            OptionStack {
                id: stack
                title: "Method"
                OptionRow { id: first; text: "Automatic"; selected: page.value === "first" }
                SplitOptionRow { id: split; text: "Shadowsocks"; openText: "Settings"; selected: page.value === "split" }
                OptionRow { id: off; text: "None"; enabled: false }
                InputOptionRow { id: input; text: "Custom"; value: "51820"; function isValid(text: string): bool { return /^\d+$/.test(text) && Number(text) < 65536; } }
            }
            ActionButton { id: after; text: "After" }
        }
    }

    Component {
        id: section

        ExpandableSection {
            width: 360
            title: "Blockers"
            expanded: false
            SwitchRow { title: "Ads"; on: true; level: 1 }
            SwitchRow { title: "Trackers"; on: true; level: 1 }
        }
    }

    Component { id: checkOption; CheckOptionRow { width: 360; text: "31173"; on: false } }

    function test_radioRowsHaveOneTabStopAndChooseWithTheArrows() {
        const group = make(choiceGroup);
        const chosen = spy(group, "chosen");
        group.chosen.connect(value => group.value = value);
        const rows = parts(group, "BaseRow");
        const checked = () => rows.map(row => row.Accessible.checked);
        compare(checked(), [false, true, false]);
        tryVerify(() => !rows[0].activeFocusOnTab && rows[1].activeFocusOnTab && !rows[2].activeFocusOnTab);
        rows[1].forceActiveFocus(Qt.TabFocusReason);
        keyClick(Qt.Key_Down);
        verify(rows[2].activeFocus && ringOf(rows[2]).visible);
        compare(checked(), [false, false, true]);
        keyClick(Qt.Key_Down);
        verify(rows[0].activeFocus, "it goes round");
        mouseClick(rows[1]);
        compare(group.value, "all");
        const count = chosen.count;
        mouseClick(rows[1]);
        compare(chosen.count, count, "it is chosen already");
        compare(rows[1].Accessible.description, "A help");
        verifySameLine([rows[0], ...parts(rows[0], "CheckSlot"), ...parts(rows[0], "RowTexts")]);
    }

    function test_theCheckMarkMovesNoText() {
        const group = make(choiceGroup);
        const places = () => parts(group, "RowTexts").map(texts => texts.mapToItem(group, 0, 0));
        const before = places();
        group.value = "none";
        compare(places(), before);
        group.enabled = false;
        compare(places(), before);
    }

    function test_theArrowsMoveInAListOfOptionsWithoutChoosing() {
        const page = make(stacks);
        const inner = item => test.Window.activeFocusItem === item || item.activeFocus;
        const chosen = spy(page.split, "chosen");
        tryVerify(() => page.split.activeFocusOnTab && !page.first.activeFocusOnTab);
        page.split.forceActiveFocus(Qt.TabFocusReason);
        keyClick(Qt.Key_Up);
        verify(inner(page.first));
        keyClick(Qt.Key_Up);
        verify(inner(page.first), "it stops at the end");
        keyClick(Qt.Key_Down);
        verify(inner(page.split));
        compare(chosen.count, 0);
        keyClick(Qt.Key_Space);
        keyClick(Qt.Key_Return);
        compare(chosen.count, 2);
        keyClick(Qt.Key_Down);
        verify(page.input.activeFocus, "what is off is skipped");
        verify(shownParts(page.input, "SmallField")[0].activeFocus);
        keyClick(Qt.Key_Tab);
        verify(page.after.activeFocus, "Tab leaves the list");
        keyClick(Qt.Key_Backtab);
        verify(inner(page.split), "and comes back to what is chosen");
        keyClick(Qt.Key_Home);
        verify(inner(page.first));
        keyClick(Qt.Key_End);
        verify(page.input.activeFocus);
    }

    function test_rightGoesToTheButtonOfAnOption() {
        const page = make(stacks);
        const [chosen, opened] = [spy(page.split, "chosen"), spy(page.split, "openRequested")];
        const [option, open] = parts(page.split, "BaseButton");
        page.split.forceActiveFocus(Qt.TabFocusReason);
        verify(option.activeFocus && ringOf(option).visible);
        keyClick(Qt.Key_Right);
        verify(open.activeFocus && ringOf(open).visible);
        keyClick(Qt.Key_Return);
        compare([chosen.count, opened.count], [0, 1]);
        keyClick(Qt.Key_Left);
        verify(option.activeFocus);
        keyClick(Qt.Key_Right);
        keyClick(Qt.Key_Up);
        verify(page.first.activeFocus);
        keyClick(Qt.Key_Down);
        verify(option.activeFocus, "it starts with the option again");
        mouseClick(open);
        compare(opened.count, 2);
        compare([option.Accessible.name, open.Accessible.name], ["Shadowsocks", "Settings"]);
        verify(option.Accessible.selected);
        verifySameLine([page.split, option, open, ...parts(open, "Icon")]);
    }

    function test_aTypedValueIsChosenWithEnter() {
        const { input } = make(stacks);
        const chosen = spy(input, "chosen");
        const field = parts(input, "SmallField")[0];
        mouseClick(input, 60, 28);
        verify(field.activeFocus);
        compare(chosen.signalArguments[0][0], "51820", "choosing the row uses its value");
        input.selected = true;
        mouseClick(input, 60, 28);
        compare(chosen.count, 1);
        field.selectAll();
        for (const digit of "99999")
            keyClick(digit);
        verify(field.invalid);
        keyClick(Qt.Key_Return);
        compare(chosen.count, 1, "not a wrong one");
        verify(field.activeFocus, "and it can be corrected");
        keyClick(Qt.Key_Backspace);
        verify(!field.invalid);
        keyClick(Qt.Key_Return);
        compare(chosen.signalArguments[1][0], "9999");
    }

    function test_enterEndsTheTypingAndTheKeysGoOnFromThere() {
        const page = make(stacks);
        const field = parts(page.input, "SmallField")[0];
        const submit = () => {
            mouseClick(field);
            verify(field.activeFocus && field.background.focused);
            keyClick(Qt.Key_Return);
            verify(!field.activeFocus && !field.background.focused);
        };
        submit();
        keyClick(Qt.Key_Tab);
        verify(page.after.activeFocus);
        submit();
        keyClick(Qt.Key_Up);
        verify(page.split.activeFocus);
        keyClick(Qt.Key_Down);
        verify(field.activeFocus, "it is a field again");
    }

    Component { id: numbers; IntValidator { bottom: 0; top: 100 } }
    Component { id: percent; InputOptionRow { width: 360; text: "Percent"; value: "50" } }

    function test_aValidatorDecidesTooWhatIsValid() {
        const row = make(percent);
        row.validator = createTemporaryObject(numbers, test);
        const chosen = spy(row, "chosen");
        const field = parts(row, "SmallField")[0];
        verify(row.valid);
        row.focusInput();
        field.selectAll();
        for (const digit of "999")
            keyClick(digit);
        verify(!row.valid && field.invalid);
        mouseClick(row, 60, 28);
        compare(chosen.count, 0);
        test.forceActiveFocus();
        compare(field.text, "50");
    }

    // The cases of wireguard-port.spec.ts.
    function test_aWrongValueGoesBackToTheLastValidOne() {
        const page = make(stacks);
        const field = parts(page.input, "SmallField")[0];
        const type = text => {
            page.input.focusInput();
            field.selectAll();
            keyClick(Qt.Key_Backspace);
            for (const digit of text)
                keyClick(digit);
        };
        type("70000");
        page.after.forceActiveFocus();
        compare(field.text, "51820");
        type("1234");
        page.after.forceActiveFocus();
        compare(field.text, "1234");
        type("");
        page.after.forceActiveFocus();
        compare(field.text, "1234");
        page.input.value = "80";
        compare(field.text, "80");
        verify(!field.invalid);
    }

    function test_aSectionOnlyAsksToOpen() {
        const item = make(section);
        const asked = spy(item, "expandRequested");
        const header = parts(item, "BaseRow")[0];
        const rows = parts(item, "SwitchRow");
        compare(item.implicitHeight, 56);
        verify(!rows[0].visible);
        compare(header.background.bottomLeftRadius, 16);
        mouseClick(header);
        compare(asked.signalArguments[0][0], true);
        verify(!item.expanded);
        item.expanded = true;
        tryCompare(item, "implicitHeight", 56 * 3 + 2);
        verify(rows[0].visible);
        compare([header, ...rows].map(row => row.background.bottomLeftRadius), [0, 0, 16]);
        compare([header, ...rows].map(row => row.background.topLeftRadius), [16, 0, 0]);
        header.forceActiveFocus(Qt.TabFocusReason);
        keyClick(Qt.Key_Tab);
        verify(rows[0].activeFocus);
        item.expanded = false;
        tryCompare(item, "implicitHeight", 56);
        verify(!rows[0].activeFocus);
    }

    function test_severalOptionsCanBeOn() {
        const row = make(checkOption);
        const asked = spy(row, "changeRequested");
        mouseClick(row);
        keyClick(Qt.Key_Return);
        compare(asked.count, 2);
        verify(!row.on && !row.Accessible.checked);
    }
}
