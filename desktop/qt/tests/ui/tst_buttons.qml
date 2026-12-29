// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

ControlCase {
    id: test

    name: "Buttons"

    readonly property string longText: "A button with a text that is so long that it takes two lines or even more of them"

    Component { id: actionButton; ActionButton { width: 300 } }
    Component { id: iconButton; IconButton { x: 50; y: 50 } }
    Component { id: textAction; TextAction {} }
    Component { id: textButton; TextButton {} }
    Component { id: checkbox; Checkbox {} }
    Component { id: chip; Chip {} }
    Component { id: savedChip; SavedChip { text: "1234 5678"; removeText: "Forget" } }
    Component {
        id: pair
        ButtonPair {
            width: 300
            ActionButton { kind: ActionButton.Cancel; text: "No" }
            ActionButton { kind: ActionButton.Main; text: "A much longer answer" }
        }
    }

    function test_everyButtonListensToMouseAndKeys_data() {
        return [
            { tag: "action button", component: actionButton, properties: { text: "Save" } },
            { tag: "icon button", component: iconButton, properties: { text: "Close", iconName: "close" } },
            { tag: "text action", component: textAction, properties: { text: "Add" } },
            { tag: "text button", component: textButton, properties: { text: "Add time" } },
            { tag: "checkbox", component: checkbox, properties: { text: "Box", on: false } },
            { tag: "chip", component: chip, properties: { text: "Owned", removable: true } }
        ];
    }

    function test_everyButtonListensToMouseAndKeys(data) {
        const button = make(data.component, data.properties);
        const clicked = spy(button, "clicked");
        mouseClick(button);
        compare(clicked.count, 1);
        verify(!ringOf(button).visible);
        for (const key of [Qt.Key_Return, Qt.Key_Enter, Qt.Key_Space])
            keyClick(key);
        compare(clicked.count, 4);
        test.forceActiveFocus();
        button.forceActiveFocus(Qt.TabFocusReason);
        verify(ringOf(button).visible);
        compare(button.Accessible.name, data.properties.text);
        button.enabled = false;
        verify(!button.activeFocus);
        mouseClick(button);
        compare(clicked.count, 4);
    }

    function test_aCancelButtonIsNeverFilled() {
        const button = make(actionButton, { text: "Cancel", kind: ActionButton.Cancel });
        compare(button.background.color.a, 0);
        button.enabled = false;
        compare(button.background.color.a, 0);
        button.kind = ActionButton.Main;
        verify(button.background.color.a > 0);
    }

    function test_twoButtonsAreAlikeWhenOneHasMoreLines() {
        const buttons = parts(make(pair), "ActionButton");
        buttons[1].text = "Yes";
        tryVerify(() => buttons[0].height === 44 && buttons[1].height === 44);
        buttons[1].text = "An answer that is so long that it takes more than one line";
        tryVerify(() => buttons[1].height > 44);
        compare([buttons[0].width, buttons[0].height], [buttons[1].width, buttons[1].height]);
    }

    // The old app has two of them, which differ only when a text needs two lines.
    function test_aSlimButtonHasLessSpaceAroundTwoLines() {
        const heights = text => [false, true].map(slim => make(actionButton, { width: 120, slim, text }).implicitHeight);
        compare(heights("Save"), [44, 44]);
        compare(heights("Create new account"), [56, 52]);
    }

    function test_anIconButtonIsLargerThanItLooks() {
        const button = make(iconButton, { text: "Close", iconName: "close" });
        const clicked = spy(button, "clicked");
        compare([button.width, button.height], [24, 24]);
        mouseClick(test, 50 - 7, 50 - 7);
        compare(clicked.count, 1);
        verify(button.activeFocus && !ringOf(button).visible);
        mouseClick(test, 50 - 10, 50 - 10);
        compare(clicked.count, 1);
    }

    function test_theTextOfAButtonStaysInTheMiddle() {
        const button = make(actionButton, { text: "Save" });
        const label = parts(button, "UiText")[0];
        const height = button.height;
        compare(height, 44);
        for (const change of [{ busy: true }, { busy: false, iconName: "open-in-new" }, { text: longText }]) {
            Object.assign(button, change);
            waitForRendering(button);
            fuzzyCompare(middle(label).x, middle(button).x, 0.51);
            verifySameLine([button, label, ...shownParts(button, "Icon"), ...shownParts(button, "Spinner")]);
            verifyInside(label, button);
        }
        verify(button.height > height);
    }

    function test_aButtonThatWaitsKeepsTheFocus() {
        const button = make(actionButton, { text: "Check", kind: ActionButton.Main });
        const color = button.background.color.toString();
        button.forceActiveFocus(Qt.TabFocusReason);
        button.waiting = true;
        verify(button.activeFocus && button.enabled);
        verify(button.background.color.toString() !== color);
        const label = parts(button, "UiText")[0].color.toString();
        button.waiting = false;
        button.enabled = false;
        compare(parts(button, "UiText")[0].color.toString(), label, "it looks like one that is off");
    }

    function test_aPairHasTheSameWidth() {
        const buttons = make(pair).children;
        compare(buttons[0].width, 144);
        compare(buttons[1].width, 144);
        verify(buttons[0].x < buttons[1].x);
    }

    function test_aCheckboxOnlyAsks() {
        const box = make(checkbox, { text: "Box", on: false });
        const asked = spy(box, "changeRequested");
        mouseClick(box);
        compare(asked.signalArguments[0][0], true);
        verify(!box.on && !box.Accessible.checked);
        box.on = true;
        verify(box.Accessible.checked);
        verifySameLine([box, ...parts(box, "CheckMark"), ...parts(box, "UiText")]);
    }

    function test_aChipWithoutACrossOnlyInforms() {
        const item = make(chip, { text: "Setting: DAITA" });
        verify(!item.activeFocusOnTab);
        compare(shownParts(item, "Icon").length, 0);
        compare(item.height, 24);
    }

    function test_aSavedChipHasTwoButtons() {
        const item = make(savedChip);
        const chosen = spy(item, "chosen");
        const removed = spy(item, "removeRequested");
        const buttons = parts(item, "BaseButton");
        compare(buttons.map(button => button.Accessible.name), ["1234 5678", "Forget"]);
        compare(item.height, 48);
        mouseClick(buttons[0]);
        keyClick(Qt.Key_Tab);
        verify(buttons[1].activeFocus);
        keyClick(Qt.Key_Return);
        compare([chosen.count, removed.count], [1, 1]);
        verifySameLine([item, ...buttons, ...parts(item, "Icon"), ...parts(item, "LineText")]);
    }
}
