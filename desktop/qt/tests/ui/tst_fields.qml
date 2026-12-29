// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtTest
import Krtek.Ui

ControlCase {
    id: test

    name: "Fields"

    readonly property string longText: "a.very.long.domain.name.that.does.not.fit.into.the.field.example.org"

    Component { id: textArea; TextArea { label: "Text"; onEdited: text => value = text } }
    Component { id: outlined; OutlinedField { width: 300; label: "Domain" } }
    Component { id: filled; FilledField { width: 300; label: "Name" } }
    Component { id: small; SmallField { label: "Port" } }
    Component { id: search; SearchField { width: 300; label: "Search"; clearText: "Clear" } }
    Component { id: row; FieldRow { width: 300; title: "Server"; placeholder: "Enter IP" } }
    Component { id: account; AccountField { width: 300; label: "Account number"; onEdited: text => value = text } }
    Component { id: code; CodeField { width: 300; label: "Voucher"; onEdited: text => value = text } }
    Component { id: multiline; MultilineField { width: 300; label: "Configuration" } }
    Component {
        id: form

        Column {
            id: ownText

            property alias text: formText

            FilledField { width: 300; label: "Private key"; fieldName: "key"; keepsText: true; secret: true }
            FilledField { width: 300; label: "Address"; fieldName: "address"; keepsText: true }
            FilledField { width: 300; label: "Something else"; value: "else" }
            MultilineField { width: 300; label: "Configuration"; fieldName: "all"; keepsText: true }
            FormText { id: formText; form: ownText }
        }
    }
    Component { id: statusLine; StatusLine { width: 300 } }
    Component {
        id: repeated

        RepeatedFields {
            width: 300
            label: "Range"
            addText: "Add range"

            function removeText(position: int): string {
                return "Remove range " + position;
            }
        }
    }

    Component {
        id: valueInField

        FieldInput { label: "Name"; width: 120 }
    }

    Component {
        id: sameText

        Item {
            property alias look: line.look
            property alias text: line.text
            property alias lineTop: line.y

            width: 120

            LineText { id: line; width: parent.width }
        }
    }

    // While nobody types, a long value is a `LineText`. It must not jump when the field gets the focus.
    function test_aValueStandsWhereAnyOtherTextWould_data() {
        return [
            { tag: "in the middle", height: 56, spaceAbove: 0, spaceBelow: 0, look: Theme.body, lineTop: 17 },
            { tag: "a little lower", height: 56, spaceAbove: 2, spaceBelow: 0, look: Theme.body, lineTop: 18 },
            { tag: "below a label", height: 56, spaceAbove: 20, spaceBelow: 5, look: Theme.body, lineTop: 24 },
            { tag: "in a small font", height: 40, spaceAbove: 0, spaceBelow: 0, look: Theme.text, lineTop: 10 }
        ];
    }

    function test_aValueStandsWhereAnyOtherTextWould(data) {
        const { height, look } = data;
        const field = createTemporaryObject(valueInField, this, { height, look, spaceAbove: data.spaceAbove, spaceBelow: data.spaceBelow, value: "10.8 Hxg" });
        const text = createTemporaryObject(sameText, this, { height, look, lineTop: data.lineTop, text: "10.8 Hxg" });
        verify(!field.shortened);
        const picture = pictureOf(field, text);
        verify(picture.equals(pictureOf(text, field)));
        // A pixel is seen, up and down.
        for (const other of [-1, 1]) {
            text.lineTop = data.lineTop + other;
            verify(!picture.equals(pictureOf(text, field)));
        }
    }

    function test_theValueOfAnOutlinedFieldIsJustBelowTheMiddle() {
        const input = parts(make(outlined, { value: "10.8.0.1" }), "FieldInput")[0];
        compare(input.height, 56);
        compare(input.lineTop, (56 - Theme.body.lineHeight) / 2 + 1);
    }

    function inputOf(field) {
        return shownParts(field, "FieldInput")[0] ?? shownParts(field, "GroupedInput")[0] ?? field;
    }

    function test_whatIsTypedStandsOnTheLineOfTheField_data() {
        return [
            { tag: "filled", component: filled },
            { tag: "outlined", component: outlined },
            { tag: "small", component: small },
            { tag: "search", component: search },
            { tag: "row", component: row },
            { tag: "account", component: account },
            { tag: "code", component: code }
        ];
    }

    // A field that sets `topPadding` itself would move the text away from its placeholder.
    function test_whatIsTypedStandsOnTheLineOfTheField(data) {
        const input = inputOf(make(data.component));
        compare(input.topPadding, input.lineTop + input.look.leading);
    }

    function type(text) {
        for (const letter of text)
            keyClick(letter);
    }

    function test_aFieldOnlyAsks_data() {
        return [
            { tag: "outlined", component: outlined },
            { tag: "filled", component: filled },
            { tag: "small", component: small }
        ];
    }

    function test_aFieldOnlyAsks(data) {
        const field = make(data.component, { value: "ab" });
        const edited = spy(field, "edited");
        const input = inputOf(field);
        mouseClick(input);
        verify(input.activeFocus);
        keyClick(Qt.Key_End);
        keyClick("c");
        compare(edited.signalArguments[0][0], "abc");
        compare(input.text, "ab", "nobody has taken it");
        field.edited.connect(text => field.value = text);
        type("cd");
        compare(input.text, "abcd");
        keyClick(Qt.Key_Home);
        keyClick("x");
        compare(input.text, "xabcd");
        compare(input.cursorPosition, 1);
        field.value = "";
        compare(input.text, "");
    }

    function test_nothingMovesWithTheContent() {
        const field = make(filled);
        const input = inputOf(field);
        compare(field.height, 56);
        for (const change of [{ value: "Home" }, { problemText: "This name is taken" }, { value: "" }, { problemText: longText }]) {
            Object.assign(field, change);
            compare(field.implicitHeight, 56);
        }
        const other = make(outlined, { removeText: "Remove", hint: "One line" });
        const button = parts(other, "IconButton")[0];
        const [height, place] = [other.implicitHeight, middle(button)];
        other.problemText = "Also one line";
        other.removable = false;
        compare(other.implicitHeight, height);
        compare(middle(button), place);
        verify(button.visible && !button.enabled);
        verifySameLine([button, inputOf(other)]);
    }

    function test_theLabelIsInTheMiddleOfTheEdge() {
        const field = make(outlined, { label: longText });
        const label = parts(field, "LineText").find(text => text.text === longText);
        const box = inputOf(field).parent;
        fuzzyCompare(middle(label).y, box.mapToItem(test, 0, 0).y, 0.01);
        verify(label.truncated);
        verifyInside(label, field);
    }

    function test_namesAndProblemsAreReadOut() {
        const input = inputOf(make(outlined, { hint: "Such as home.arpa" }));
        compare(input.Accessible.name, "Domain");
        compare(input.Accessible.description, "Such as home.arpa");
        input.problemText = "Not a domain";
        compare(input.Accessible.description, "Not a domain");
        const secret = inputOf(make(filled, { label: "Private key", secret: true, value: "abc" }));
        compare(secret.displayText, "\u2022\u2022\u2022");
        compare(secret.Accessible.description, "Private key");
    }

    function test_aLongTextIsShortenedWhileNobodyTypes() {
        const field = make(outlined, { value: longText });
        const input = inputOf(field);
        const rest = shownParts(input, "LineText")[0];
        compare(rest.text, longText);
        verify(rest.truncated);
        input.forceActiveFocus();
        verify(!rest.visible);
        verify(Qt.colorEqual(input.color, Theme.ink));
    }

    function test_enterIsForThePage() {
        const field = make(outlined, { value: "x" });
        const accepted = spy(field, "accepted");
        field.focusInput();
        keyClick(Qt.Key_Return);
        compare(accepted.count, 1);
    }

    function test_theSearchWaitsForAPause() {
        const field = make(search);
        const searched = spy(field, "searched");
        field.forceActiveFocus();
        type("got");
        compare(searched.count, 0);
        tryCompare(searched, "count", 1);
        compare(searched.signalArguments[0][0], "got");
        const clear = shownParts(field, "IconButton")[0];
        mouseClick(clear);
        compare(searched.count, 2);
        compare(searched.signalArguments[1][0], "");
        verify(field.activeFocus && !clear.visible);
        compare(field.text, "");
        verifySameLine([field, ...parts(field, "Icon"), clear]);
    }

    function test_theAccountNumberIsGrouped() {
        const field = make(account);
        const input = inputOf(field);
        const edited = spy(field, "edited");
        field.focusInput();
        type("12345x");
        compare([input.text, field.value, input.cursorPosition], ["1234 5", "12345", 6]);
        keyClick(Qt.Key_Backspace);
        compare([input.text, input.cursorPosition], ["1234", 4]);
        type("5678");
        // Behind the space, Backspace takes the digit in front of it.
        input.cursorPosition = 5;
        keyClick(Qt.Key_Backspace);
        compare([input.text, field.value, input.cursorPosition], ["1235 678", "1235678", 3]);
        input.cursorPosition = 4;
        keyClick(Qt.Key_Delete);
        compare([input.text, input.cursorPosition], ["1235 78", 5]);
        keyClick(Qt.Key_A, Qt.ControlModifier);
        keyClick(Qt.Key_Backspace);
        compare([input.text, field.value], ["", ""]);
        helper.copy(" 1111-2222 3333.4444 ");
        keyClick(Qt.Key_V, Qt.ControlModifier);
        compare([input.text, field.value], ["1111 2222 3333 4444", "1111222233334444"]);
        const count = edited.count;
        field.value = "99999";
        compare([input.text, edited.count], ["9999 9", count]);
    }

    function test_theAccountNumberCanBeHidden() {
        const field = make(account, { value: "12345" });
        const asked = spy(field, "hideRequested");
        const button = parts(field, "IconButton")[0];
        compare(button.Accessible.name, "Hide account number");
        mouseClick(button);
        compare(asked.signalArguments[0][0], true);
        const box = [field.height, middle(button)];
        field.numberHidden = true;
        compare(button.Accessible.name, "Show account number");
        compare(inputOf(field).displayText, "\u2022".repeat(6));
        compare([field.height, middle(button)], box);
        verifySameLine([button, inputOf(field)]);
    }

    function test_aCodeHasCapitalsAndAnEnd() {
        const field = make(code);
        field.forceActiveFocus();
        type("abcd");
        compare([field.text, field.value], ["ABCD-", "ABCD"]);
        keyClick(Qt.Key_Backspace);
        compare(field.text, "ABC");
        type("defghijklmnopqrs");
        compare([field.text, field.value], ["ABCD-EFGH-IJKL-MNOP", "ABCDEFGHIJKLMNOP"]);
    }

    function test_theFocusFollowsRowsThatComeAndGo() {
        const list = make(repeated, { rows: helper.ranges(["10.0.0.0/8", "b", "c"]) });
        const fields = () => parts(list, "OutlinedField");
        const add = parts(list, "TextAction")[0];
        const last = inputOf(fields()[2]);
        mouseClick(add);
        compare(fields().length, 4);
        verify(inputOf(fields()[3]).activeFocus, "the new field");
        verify(!add.enabled, "there is an empty one");
        const remove = index => parts(fields()[index], "IconButton")[0];
        compare(remove(1).Accessible.name, "Remove range 2");
        remove(1).forceActiveFocus(Qt.TabFocusReason);
        keyClick(Qt.Key_Return);
        compare(fields().length, 3);
        verify(last.activeFocus, "the one that takes its place, and still the same field");
        compare(remove(1).Accessible.name, "Remove range 2");
        mouseClick(remove(2));
        verify(last.activeFocus);
        mouseClick(remove(1));
        verify(inputOf(fields()[0]).activeFocus);
        mouseClick(remove(0));
        compare(fields().length, 1);
        compare(inputOf(fields()[0]).text, "");
        verify(!remove(0).enabled);
        compare(list.rows.canAdd, false);
    }

    function test_rowsSayWhatIsWrong() {
        const list = make(repeated, { rows: helper.ranges(["10.0.0.0/8"]) });
        const add = parts(list, "TextAction")[0];
        const field = parts(list, "OutlinedField")[0];
        compare(field.hint, "A private range");
        verify(add.enabled);
        field.focusInput();
        keyClick(Qt.Key_A, Qt.ControlModifier);
        type("bad");
        compare([field.value, field.problemText], ["bad", "Not a range"]);
        verify(!add.enabled);
    }

    function test_aPastedListGetsAFieldForEach_data() {
        return [
            { tag: "keyboard", paste: () => keyClick(Qt.Key_V, Qt.ControlModifier) },
            { tag: "menu", paste: () => test.pasteWithTheMenu() }
        ];
    }

    function pasteWithTheMenu() {
        const input = findFocused();
        mouseClick(input, 20, 20, Qt.RightButton);
        const menu = findMenu(input);
        tryVerify(() => menu.opened);
        const options = parts(menu.contentItem, "MenuOption");
        compare(options.map(option => option.text), ["Cut", "Copy", "Paste", "Select All"]);
        mouseClick(options[2]);
        tryVerify(() => !menu.visible);
    }

    function findFocused() {
        return test.Window.activeFocusItem;
    }

    function findMenu(input) {
        return Array.from(parts(input, "TextMenu")[0].data).find(child => child.toString().startsWith("Menu_"));
    }

    function test_aPastedListGetsAFieldForEach(data) {
        const list = make(repeated, { rows: helper.ranges(["1"]) });
        parts(list, "OutlinedField")[0].focusInput();
        helper.copy("0.0.0.0/8\r\n192.168.1.0/24, 172.16.0.0/12\n");
        keyClick(Qt.Key_End);
        data.paste();
        tryCompare(parts(list, "OutlinedField"), "length", 3);
        const fields = parts(list, "OutlinedField");
        compare(fields.map(field => field.value), ["10.0.0.0/8", "192.168.1.0/24", "172.16.0.0/12"]);
        verify(inputOf(fields[2]).activeFocus);
    }

    function test_nothingIsPastedIntoALockedField() {
        const list = make(repeated, { rows: helper.ranges(["10.0.0.0/8"]) });
        const input = inputOf(parts(list, "OutlinedField")[0]);
        const pasted = spy(input, "linesPasted");
        input.readOnly = true;
        input.forceActiveFocus();
        helper.copy("192.168.1.0/24\n172.16.0.0/12");
        keyClick(Qt.Key_V, Qt.ControlModifier);
        compare([pasted.count, input.text], [0, "10.0.0.0/8"]);
        input.readOnly = false;
        keyClick(Qt.Key_V, Qt.ControlModifier);
        compare(pasted.count, 1);
    }

    function test_theMenuOfAFieldCutsAndCopies() {
        const field = make(filled, { value: "abc" });
        field.edited.connect(text => field.value = text);
        const input = inputOf(field);
        const choose = position => {
            mouseClick(input, 20, 30, Qt.RightButton);
            const menu = findMenu(input);
            tryVerify(() => menu.opened);
            mouseClick(parts(menu.contentItem, "MenuOption")[position]);
            tryVerify(() => !menu.visible);
            verify(input.activeFocus);
        };
        choose(3);
        compare(input.selectedText, "abc");
        choose(0);
        compare(field.value, "");
        choose(2);
        compare(field.value, "abc");
    }

    function test_aTextOfSeveralLinesGrows() {
        const field = make(multiline);
        const label = shownParts(field, "LineText")[0];
        const input = field.children.find(child => child.cursorRectangle !== undefined);
        compare(field.implicitHeight, 231);
        compare(label.look, Theme.body);
        field.focusInput();
        compare(label.look, Theme.small);
        const edited = spy(field, "edited");
        field.edited.connect(text => field.value = text);
        type("ab");
        keyClick(Qt.Key_Return);
        type("c");
        compare(field.value, "ab\nc");
        compare(edited.count, 4);
        compare(input.positionToRectangle(3).y - input.positionToRectangle(0).y, 22);
        field.value = "1\n".repeat(19) + "20";
        compare(field.implicitHeight, 24 + 20 * 22 + 9 + 1);
        compare(input.Accessible.name, "Configuration");
        compare(input.Accessible.role, Accessible.EditableText);
    }

    function test_tabLeavesATextOfSeveralLines() {
        const field = make(multiline);
        const next = make(filled);
        field.focusInput();
        keyClick(Qt.Key_Tab);
        verify(next.activeFocus);
        keyClick(Qt.Key_Backtab);
        verify(field.activeFocus);
        compare(field.typed, "");
    }

    function test_aFormKeepsItsOwnText() {
        const group = make(form);
        const [key, address] = parts(group, "FilledField");
        const edited = spy(key, "edited");
        key.focusInput();
        type("secret");
        compare(edited.count, 6);
        compare(key.value, "");
        address.focusInput();
        type("10");
        parts(group, "MultilineField")[0].focusInput();
        type("x");
        const read = () => {
            const texts = group.text.read();
            return [texts.key, texts.address, texts.all, Object.keys(texts).length];
        };
        compare(read(), ["secret", "10", "x", 3]);
        group.text.clear();
        compare(read(), ["", "", "", 3]);
        // Nothing can bring it back.
        inputOf(key).undo();
        compare(inputOf(key).text, "");
        compare(parts(group, "FilledField")[2].value, "else");
    }

    function test_aLongTextScrollsInItsBox() {
        const next = make(small);
        const box = make(textArea, { y: 100, height: 120 });
        const edited = spy(box, "edited");
        const [area] = parts(box, "ScrollArea");
        // Below the text.
        mouseClick(box, 100, 110);
        const input = Window.activeFocusItem;
        verify(input.hasOwnProperty("cursorRectangle"));
        for (let line = 0; line < 12; ++line) {
            keyClick(Qt.Key_A);
            keyClick(Qt.Key_Return);
        }
        compare([edited.count, box.value], [24, "a\n".repeat(12)]);
        // The line where the user types can be seen.
        tryVerify(() => area.contentY > 0 && input.cursorRectangle.y + input.cursorRectangle.height <= area.contentY + area.height);
        keyClick(Qt.Key_Home, Qt.ControlModifier);
        tryVerify(() => input.cursorRectangle.y >= area.contentY);
        compare(box.height, 120);
        // Tab leaves it.
        keyClick(Qt.Key_Tab);
        compare([edited.count, next.activeFocus], [24, true]);
        // Whoever comes back finds the line again.
        input.cursorPosition = input.length;
        keyClick(Qt.Key_Backtab, Qt.ShiftModifier);
        verify(input.activeFocus);
        wait(0);
        tryVerify(() => input.cursorRectangle.y >= area.contentY && input.cursorRectangle.y + input.cursorRectangle.height <= area.contentY + area.height);
    }

    function test_whatWasDeletedIsForgottenToo() {
        const group = make(form);
        const all = parts(group, "MultilineField")[0];
        const fields = [parts(group, "FilledField")[1], all];
        const inputs = [inputOf(fields[0]), all.children.find(child => child.cursorRectangle !== undefined)];
        fields.forEach((field, i) => {
            field.focusInput();
            type("ab");
            compare(field.typed, "ab");
            keyClick(Qt.Key_A, Qt.ControlModifier);
            keyClick(Qt.Key_Delete);
            compare(field.typed, "");
            // It could still be brought back.
            inputs[i].undo();
            compare(field.typed, "ab");
            inputs[i].redo();
            compare(field.typed, "");
            verify(inputs[i].canUndo);
        });
        group.text.clear();
        for (const input of inputs) {
            input.undo();
            compare(input.text, "", input.Accessible.name);
        }
    }

    function test_aPastedTextHasTheSameLines() {
        const field = make(multiline, { keepsText: true });
        const input = field.children.find(child => child.cursorRectangle !== undefined);
        field.focusInput();
        type("x");
        helper.copy("a\nb\nc");
        keyClick(Qt.Key_V, Qt.ControlModifier);
        compare(field.typed, "xa\nb\nc");
        const top = position => input.positionToRectangle(position).y;
        compare([top(3) - top(0), top(5) - top(3)], [22, 22]);
        // It is one step for undo.
        keyClick(Qt.Key_Z, Qt.ControlModifier);
        compare(field.typed, "x");
    }

    function test_theStatusHasAHeightOfItsOwn() {
        const line = make(statusLine);
        compare(line.implicitHeight, 20);
        line.text = "Checking";
        line.busy = true;
        compare(line.implicitHeight, 20);
        waitForRendering(line);
        verifySameLine([parts(line, "Spinner")[0], parts(line, "Note")[0]]);
        line.failed = true;
        compare(line.Accessible.role, Accessible.AlertMessage);
    }
}
