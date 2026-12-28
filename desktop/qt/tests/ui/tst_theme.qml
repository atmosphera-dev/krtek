// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtTest
import Krtek.Ui

TestCase {
    id: test

    name: "Theme"

    Component {
        id: lines

        UiText {}
    }

    function cleanup() {
        Theme.windowSize = Qt.size(Theme.windowWidth, Theme.windowHeight);
        Theme.reducedMotion = false;
    }

    function test_smallestWindowIsNotLargerThanTheFirst() {
        verify(Theme.smallestWindowWidth <= Theme.windowWidth);
        verify(Theme.smallestWindowHeight <= Theme.windowHeight);
    }

    function test_aSmallWindowHasSmallerSlots_data() {
        return [
            { size: Qt.size(800, 640), compact: false },
            { size: Qt.size(720, 560), compact: false },
            { size: Qt.size(719, 640), compact: true },
            { size: Qt.size(800, 559), compact: true }
        ];
    }

    function test_aSmallWindowHasSmallerSlots(data) {
        Theme.windowSize = data.size;
        compare(Theme.compact, data.compact);
        compare(Theme.titleBarHeight, data.compact ? 52 : 64);
        compare(Theme.noticeHeight, data.compact ? 164 : 172);
    }

    function test_nothingMovesWithReducedMotion() {
        compare(Theme.pageMotion, 450);
        Theme.reducedMotion = true;
        compare([Theme.quick, Theme.menuMotion, Theme.dialogMotion, Theme.pageMotion], [0, 0, 0, 0]);
    }

    function test_aTextIsAsHighAsItsLines_data() {
        return [Theme.status, Theme.pageTitle, Theme.title, Theme.text, Theme.noticeText, Theme.accountNumber]
            .map(look => ({ tag: look.size, look: look }));
    }

    function test_aTextIsAsHighAsItsLines(data) {
        const text = createTemporaryObject(lines, test, { look: data.look, text: "One" });
        compare(text.implicitHeight, data.look.lineHeight);
        text.text = "One\nTwo\nThree";
        compare(text.implicitHeight, 3 * data.look.lineHeight);
        text.text = "\u1001\u103b\u102d\u1010\u103a\u1006\u1000\u103a";
        compare(text.implicitHeight, data.look.lineHeight);
        // In the middle of its line, like in a browser.
        const above = text.topPadding + data.look.metrics.ascent;
        const below = data.look.lineHeight - above;
        fuzzyCompare(above - data.look.metrics.ascent, below - data.look.metrics.descent, 2);
    }
}
