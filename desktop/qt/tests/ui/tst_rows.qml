// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

ControlCase {
    id: test

    name: "Rows"

    readonly property string longText: "A text that is much too long for one row of a card in this window"

    Component {
        id: card

        Group {
            property alias first: first
            property alias dimmed: dimmed
            property alias last: last

            width: 380

            ActionRow { id: first; title: "First"; iconName: "info"; value: "3"; opensPage: true }
            ActionRow { id: dimmed; title: "Second"; subtitle: "Not now"; enabled: false }
            SwitchRow { id: last; title: "Last"; subtitle: "Off"; iconName: "security"; on: false }
        }
    }

    Component {
        id: actionRow

        ActionRow { width: 380 }
    }

    Component {
        id: switchRow

        SwitchRow { width: 380 }
    }

    Component {
        id: valueRow

        ValueRow { width: 380 }
    }

    function test_mouseAndKeysPressARow() {
        const row = make(card).first;
        const clicked = spy(row, "clicked");
        mouseClick(row);
        compare(clicked.count, 1);
        for (const key of [Qt.Key_Return, Qt.Key_Enter, Qt.Key_Space])
            keyClick(key);
        compare(clicked.count, 4);
    }

    function test_theRingIsOnlyForTheKeyboard() {
        const group = make(card);
        mouseClick(group.first);
        verify(group.first.activeFocus);
        verify(!ringOf(group.first).visible);
        keyClick(Qt.Key_Tab);
        verify(group.last.activeFocus, "a dimmed row is skipped");
        verify(ringOf(group.last).visible);
        keyClick(Qt.Key_Backtab);
        verify(ringOf(group.first).visible);
    }

    function test_aDimmedRowDoesNothingButIsThere() {
        const row = make(card).dimmed;
        const clicked = spy(row, "clicked");
        mouseClick(row);
        compare(clicked.count, 0);
        compare(row.contentItem.opacity, Theme.dimmed);
        compare(row.Accessible.name, "Second");
        compare(row.Accessible.description, "Not now");
        compare(row.height, 56);
    }

    function test_aSwitchOnlyAsks() {
        const row = make(card).last;
        const asked = spy(row, "changeRequested");
        mouseClick(row);
        compare(asked.signalArguments[0][0], true);
        compare(row.on, false);
        verify(!row.Accessible.checked);
        row.on = true;
        verify(row.Accessible.checked);
        keyClick(Qt.Key_Return);
        compare(asked.signalArguments[1][0], false);
    }

    function test_allRowsAreAsHighWhateverTheyShow() {
        const group = make(card);
        for (const change of [{ title: longText, subtitle: longText, value: longText }, { subtitle: "", value: "" }]) {
            Object.assign(group.first, change);
            waitForRendering(group);
            compare([group.first.y, group.dimmed.y, group.last.y], [0, 56, 112]);
        }
        const wrapping = make(switchRow, { title: "Title", on: false, wraps: true });
        compare(wrapping.implicitHeight, 56);
        wrapping.subtitle = longText + ". " + longText;
        const texts = parts(wrapping, "RowTexts")[0];
        tryVerify(() => texts.implicitHeight >= 22 + 40);
        compare(wrapping.implicitHeight, texts.implicitHeight + 12);
    }

    function test_partsAreOnOneLine() {
        const row = make(actionRow, { title: "Title", iconName: "info", value: "Value", opensPage: true });
        verifySameLine([row, ...shownParts(row, "Icon"), ...shownParts(row, "LineText")]);
        const both = make(switchRow, { title: "Title", subtitle: "Two lines", iconName: "info", on: true });
        verifySameLine([both, ...shownParts(both, "Icon"), ...parts(both, "RowTexts"), ...parts(both, "SwitchTrack")]);
    }

    function test_aValueDoesNotMoveTheTitle() {
        const texts = value => parts(make(actionRow, { title: "Active features", iconName: "auto-awesome", opensPage: true, value: value }), "RowTexts")[0].mapToItem(test, 0, 0).x;
        const place = texts("");
        for (const value of ["1", "None", "10.8.0.0/24, 192.168.0.0/16, 172.16.0.0/12, fd00:1234::/32"])
            compare(texts(value), place, value);
    }

    function test_theThumbIsInTheMiddleOfItsSide() {
        const row = make(switchRow, { title: "Title", on: false });
        const track = parts(row, "SwitchTrack")[0];
        const thumb = track.children[0].children[0];
        for (const on of [false, true]) {
            row.on = on;
            tryCompare(thumb, "width", on ? 24 : 16);
            tryVerify(() => thumb.mapToItem(track, thumb.width / 2, 0).x === (on ? 36 : 16));
            fuzzyCompare(thumb.mapToItem(track, 0, thumb.height / 2).y, 16, 0.01);
        }
    }

    function test_longTextsStayInsideAndAreInTheTooltip() {
        const row = make(actionRow, { title: longText, subtitle: longText, value: longText, opensPage: true, iconName: "info" });
        for (const text of parts(row, "LineText")) {
            verify(text.truncated, text.text);
            verifyInside(text, row);
        }
        for (const icon of shownParts(row, "Icon"))
            verifyInside(icon, row);
        const title = parts(row, "LineText")[0];
        const tip = title.data.find(child => child.toString().startsWith("Tip"));
        mouseMove(title, 5, 5);
        tryVerify(() => tip.opened);
        compare(tip.contentItem.text, longText);
        mouseMove(test, 0, 599);
        tryVerify(() => !tip.visible);
    }

    function test_theCornersFollowTheRowsThatAreThere() {
        const group = make(card);
        const corners = row => [row.background.topLeftRadius, row.background.bottomLeftRadius];
        compare([corners(group.first), corners(group.dimmed), corners(group.last)], [[15, 0], [0, 0], [0, 15]]);
        group.last.visible = false;
        compare(corners(group.dimmed), [0, 15]);
        group.last.visible = true;
        compare(corners(group.dimmed), [0, 0]);
    }

    Component {
        id: growing

        Group {
            property alias list: list
            property alias last: last
            width: 380

            Repeater { id: list; model: 0; ActionRow { title: "Row" } }
            ActionRow { id: last; title: "Last" }
        }
    }

    function test_theCornersFollowRowsOfAList() {
        const group = make(growing);
        const corners = row => [row.background.topLeftRadius, row.background.bottomLeftRadius];
        compare(corners(group.last), [15, 15]);
        group.list.model = 2;
        compare(group.list.count, 2);
        const all = () => [group.list.itemAt(0), group.list.itemAt(1), group.last].map(corners).join(" ");
        tryVerify(() => all() === "15,0 0,0 0,15");
        group.list.model = 0;
        tryVerify(() => corners(group.last).join() === "15,15");
    }

    function test_aValueCanBeSelected() {
        const row = make(valueRow, { title: "Relay", value: "se-got-wg-001" });
        const value = parts(row, "QQuickTextEdit")[0] ?? parts(row, "TextEdit")[0];
        compare(row.implicitHeight, 56);
        value.forceActiveFocus();
        keyClick(Qt.Key_A, Qt.ControlModifier);
        compare(value.selectedText, "se-got-wg-001");
        keyClick(Qt.Key_X);
        compare(value.text, "se-got-wg-001");
        compare(value.Accessible.name, "Relay: se-got-wg-001");
    }

    function test_saysThatABrowserOpens() {
        const row = make(actionRow, { title: "Privacy policy", opensBrowser: true });
        compare(row.Accessible.description, "Opens externally");
    }
}
