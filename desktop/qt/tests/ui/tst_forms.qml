// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtTest
import Krtek.Ui

ControlCase {
    id: test

    name: "Forms"

    readonly property var kinds: [{ value: 1, text: "Shadowsocks" }, { value: 2, text: "SOCKS5 remote" }, { value: 3, text: "SOCKS5 local" }]

    Component {
        id: form

        FormGroup {
            property alias field: field
            property alias choice: choice
            property alias login: login
            property alias protocol: protocol
            width: 400
            title: "Server"
            help: ["Where it is"]

            FieldRow { id: field; title: "Name"; placeholder: "Enter name"; onEdited: text => value = text }
            SelectRow { id: choice; title: "Type"; options: test.kinds; value: 1; onChosen: picked => value = picked }
            SwitchFormRow { id: login; title: "Login"; on: false; onChangeRequested: wanted => on = wanted }
            RadioFormRow { id: protocol; title: "Protocol"; options: [{ value: false, text: "TCP" }, { value: true, text: "UDP" }]; value: false; onChosen: picked => value = picked }
        }
    }

    function test_theNameOfARowIsAPartOfIt() {
        const group = make(form);
        mouseClick(group.field, 30, 28);
        verify(group.field.focused);
        keyClick("a");
        compare(group.field.value, "a");
        mouseClick(group.login, 30, 28);
        compare([group.login.on, group.login.focused, group.field.focused], [true, true, false]);
        // Pressed itself, it is not pressed twice.
        mouseClick(group.login, group.login.width - 30, 28);
        compare(group.login.on, false);
        mouseClick(group.choice, 30, 28);
        verify(group.choice.focused);
        compare(group.choice.value, 1);
    }

    function test_rowsShareALineAndNothingMoves() {
        const group = make(form);
        const rows = [group.field, group.choice, group.login, group.protocol];
        for (let i = 1; i < rows.length; ++i)
            compare(rows[i].y - rows[i - 1].y, Theme.rowHeight - 1);
        const height = group.height;
        group.field.problemText = "Wrong";
        verify(group.field.invalid);
        compare(group.height, height);
        // The one with an outline is over its neighbours.
        verify(group.field.z > group.choice.z);
    }

    function test_theKeysChooseWithoutOpening() {
        const row = make(form).choice;
        mouseClick(row, 30, 28);
        const steps = [[Qt.Key_Down, 2], [Qt.Key_Down, 3], [Qt.Key_Down, 3], [Qt.Key_Home, 1], [Qt.Key_End, 3], [Qt.Key_Up, 2]];
        for (const [key, value] of steps) {
            keyClick(key);
            compare(row.value, value);
        }
        // Letters that follow each other are one search.
        for (const letter of "socks5 l")
            keyClick(letter === " " ? Qt.Key_Space : letter);
        compare(row.value, 3);
        wait(600);
        keyClick("s");
        keyClick("h");
        compare(row.value, 1);
        compare(row.Window.activeFocusItem.Accessible.description, "Shadowsocks");
        const chosen = spy(row, "chosen");
        keyClick(Qt.Key_Home);
        compare(chosen.count, 0);
    }

    function test_theListOpensWithTheMouse() {
        const row = make(form).choice;
        mouseClick(row, row.width - 30, 28);
        const menu = row.menu;
        tryVerify(() => menu.opened);
        const list = menu.contentItem;
        compare(list.count, 3);
        mouseClick(list, 60, list.contentHeight - 10);
        compare(row.value, 3);
        tryVerify(() => !menu.visible);
        mouseClick(row, row.width - 30, 28);
        tryVerify(() => menu.opened);
        keyClick(Qt.Key_Escape);
        tryVerify(() => !menu.visible);
        verify(row.focused);
        // It goes with the focus.
        mouseClick(row, row.width - 30, 28);
        tryVerify(() => menu.opened);
        keyClick(Qt.Key_Tab);
        tryVerify(() => !menu.visible);
    }

    function test_theArrowsChooseARadioButton() {
        const row = make(form).protocol;
        const [tcp, udp] = parts(row, "BaseButton");
        mouseClick(udp);
        compare([row.value, row.focused], [true, true]);
        keyClick(Qt.Key_Left);
        compare([row.value, tcp.activeFocus], [false, true]);
        keyClick(Qt.Key_Right);
        compare([row.value, udp.activeFocus], [true, true]);
        keyClick(Qt.Key_Down);
        compare(row.value, false);
        compare([tcp.checked, udp.checked], [true, false]);
    }
}
