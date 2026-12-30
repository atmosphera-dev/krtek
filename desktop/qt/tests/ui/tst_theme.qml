// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Templates as T
import QtTest
import Krtek.Ui

ControlCase {
    id: test

    name: "Theme"

    Component {
        id: lines

        UiText {}
    }

    Component {
        id: selectableLines

        SelectableText {}
    }

    function cleanup() {
        Theme.windowSize = Qt.size(Theme.windowWidth, Theme.windowHeight);
        Theme.reducedMotion = false;
    }

    Component {
        id: popups

        T.Popup {
            enter: PopupEntering {}
            exit: PopupLeaving {}
        }
    }

    Component { id: inOut; NumberAnimation { easing: Theme.curves.easeInOut } }

    function test_theCurvesOfABrowserReachTheAnimations() {
        const pointsOf = animation => {
            compare(animation.easing.type, Easing.BezierSpline);
            return Array.from(animation.easing.bezierCurve);
        };
        const popup = createTemporaryObject(popups, test);
        // Qt makes the animations when they run for the first time.
        popup.open();
        tryVerify(() => popup.opened);
        popup.close();
        tryVerify(() => !popup.visible);
        for (const transition of [popup.enter, popup.exit]) {
            compare(transition.animations.length, 2);
            for (const animation of transition.animations)
                compare(pointsOf(animation), [0.25, 0.1, 0.25, 1, 1, 1]);
        }
        compare(pointsOf(createTemporaryObject(inOut, test)), [0.42, 0, 0.58, 1, 1, 1]);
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

    // Two kinds of text of Qt, which put letters at different places by themselves.
    function test_aTextToSelectLooksLikeAnyOther() {
        const look = { look: Theme.strongText, text: "One Hxg\nTwo", width: 100 };
        const plain = createTemporaryObject(lines, test, look);
        const selectable = createTemporaryObject(selectableLines, test, look);
        compare(selectable.implicitHeight, plain.implicitHeight);
        verify(pictureOf(selectable, plain).equals(pictureOf(plain, selectable)));
        selectable.text = plain.text = "Three";
        compare(selectable.implicitHeight, plain.implicitHeight);
        verify(pictureOf(selectable, plain).equals(pictureOf(plain, selectable)));
    }

    Component {
        id: bullets

        BulletList { width: 200; look: Theme.body; texts: ["One", "Two"] }
    }

    Component {
        id: steady

        SteadyText { width: 100; shown: 0; texts: ["Short", "A text that needs more than one line"] }
    }

    function test_aListHasOnePointForEachSentence() {
        const list = createTemporaryObject(bullets, test);
        tryCompare(list, "implicitHeight", 2 * Theme.body.lineHeight);
        list.texts = ["One", "Two", "Three"];
        tryCompare(list, "implicitHeight", 3 * Theme.body.lineHeight);
    }

    function test_dividedEntriesHaveNoOuterDividers() {
        const list = createTemporaryObject(bullets, test, { divided: true });
        const height = Theme.body.lineHeight + 2 * Theme.groupGap;
        tryCompare(list, "implicitHeight", 2 * height + 1);
        list.texts = ["One"];
        tryCompare(list, "implicitHeight", height);
        list.texts = [];
        tryCompare(list, "implicitHeight", 0);
    }

    function test_aSteadyTextHasRoomForTheLongest() {
        const text = createTemporaryObject(steady, test);
        const height = text.implicitHeight;
        verify(height > Theme.text.lineHeight);
        compare([text.children[0].opacity, text.children[1].opacity], [1, 0]);
        text.shown = 1;
        compare([text.children[0].opacity, text.children[1].opacity], [0, 1]);
        compare(text.implicitHeight, height);
        compare(text.spokenText, text.texts[1]);
        text.texts = ["Kurz", "Etwas anderes"];
        compare(text.spokenText, "Etwas anderes");
    }

    function test_nothingMovesWithReducedMotion() {
        compare(Theme.pageMotion, 450);
        Theme.reducedMotion = true;
        compare([Theme.quick, Theme.menuMotion, Theme.dialogMotion, Theme.pageMotion], [0, 0, 0, 0]);
    }

    function test_aTextIsAsHighAsItsLines_data() {
        return [Theme.pageTitle, Theme.title, Theme.text, Theme.noticeText, Theme.accountNumber]
            .map(look => ({ tag: look.size, look: look }));
    }

    function test_aTextIsAsHighAsItsLines(data) {
        const text = createTemporaryObject(lines, test, { look: data.look, text: "One" });
        compare(text.implicitHeight, data.look.lineHeight);
        text.text = "One\nTwo\nThree";
        compare(text.implicitHeight, 3 * data.look.lineHeight);
    }

    // The baselines that Chromium has for the same fonts, sizes and lines.
    function test_theLettersStandWhereABrowserPutsThem_data() {
        return [
            { tag: "status", baseline: 35 },
            { tag: "wordmark", baseline: 25 },
            { tag: "pageTitle", baseline: 23 },
            { tag: "heading", baseline: 18 },
            { tag: "title", baseline: 16 },
            { tag: "text", baseline: 15 },
            { tag: "small", baseline: 12 },
            { tag: "noticeText", baseline: 13 }
        ];
    }

    function test_theLettersStandWhereABrowserPutsThem(data) {
        const text = createTemporaryObject(lines, test, { look: Theme[data.tag], text: "Hx" });
        fuzzyCompare(text.baselineOffset, data.baseline, 0.02);
        // Those of other fonts too, and the text has the same height.
        for (const other of ["Русский", "ภาษาไทย", "မြန်မာ", "Hx Русский"]) {
            text.text = other;
            tryVerify(() => Math.abs(text.baselineOffset - data.baseline) < 0.02, 5000, other);
            if (!text.look.display) // where some letters are higher than their line
                compare(text.implicitHeight, text.look.lineHeight);
        }
        text.text = "Hx";
        tryVerify(() => Math.abs(text.baselineOffset - data.baseline) < 0.02);
        // In the middle of something higher they are lower by half of the rest.
        text.verticalAlignment = Text.AlignVCenter;
        text.height = text.implicitHeight + 20;
        for (const other of ["Hx", "Русский"]) {
            text.text = other;
            tryVerify(() => Math.abs(text.baselineOffset - data.baseline - (text.height - text.implicitHeight) / 2) < 0.02, 5000, other);
        }
    }
}
