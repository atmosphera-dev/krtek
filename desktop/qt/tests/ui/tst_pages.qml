// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

ControlCase {
    id: test

    name: "Pages"

    Component {
        id: pages

        PageFrame {
            property alias field: field
            property alias last: last
            property alias foot: foot
            width: 400
            height: 500
            title: "Split DNS"

            OutlinedField { id: field; label: "Domain"; onEdited: text => value = text }
            Repeater { model: 10; ActionButton { text: "Button" } }
            ActionButton { id: last; text: "Last" }

            footer: EditorFooter { id: foot; cancelText: "Cancel"; saveText: "Save" }
        }
    }

    Component {
        id: longLists

        PageFrame {
            property alias rows: rows
            width: 400
            height: 500
            title: "Languages"

            OptionList {
                label: "Languages"

                Repeater {
                    id: rows

                    model: 20
                    OptionRow { wraps: false; text: "A row with a text that takes two lines or more without any width" }
                }
            }
        }
    }

    function test_aLongListOpensInTheMiddle_data() {
        return [{ tag: "in the middle", row: 10, y: 0 }, { tag: "first", row: 0, y: 1 }, { tag: "last", row: 19, y: -1 }];
    }

    function test_aLongListOpensInTheMiddle(data) {
        // Before anything is drawn, as when a page opens.
        const page = createTemporaryObject(longLists, test);
        const row = page.rows.itemAt(data.row);
        page.middleItem = row;
        page.goTo("", false);
        const area = page.scrollArea;
        const end = area.contentHeight - area.height;
        const middle = row.mapToItem(area, 0, row.height / 2).y;
        if (data.y === 0)
            fuzzyCompare(middle, area.height / 2, 1);
        else
            compare(area.contentY, data.y > 0 ? 0 : end);
        // The user goes on from there, and comes back to it.
        for (const position of [7, 0]) {
            area.contentY = position;
            page.goTo("", true);
            compare(area.contentY, position);
        }
        waitForRendering(page);
        area.contentY = 0;
        page.goTo("", false);
        if (data.y === 0)
            fuzzyCompare(row.mapToItem(area, 0, row.height / 2).y, area.height / 2, 1);
    }

    Component {
        id: growing

        ScrollArea {
            id: growingArea

            property alias added: added
            property alias answer: answer
            width: 300
            height: 200

            ColumnLayout {
                width: growingArea.viewWidth

                Repeater { id: added; model: 0; Item { implicitHeight: 100 } }
                Item { implicitHeight: 150 }
                Note { id: answer; text: "Filled in" }
            }
        }
    }

    // Before the next frame, as after a button that adds a field above its answer.
    function test_whatIsShownIsSeenAlsoWhenARowHasJustBeenAdded() {
        const area = make(growing);
        area.show(area.answer);
        compare(area.contentY, 0);
        area.added.model = 2;
        area.show(area.answer);
        verify(area.contentY > 100);
        waitForRendering(area);
        verifyInside(area.answer, area);
    }

    function test_aTextBetweenRowsIsNoRow() {
        const rows = make(notedRows).switches;
        compare(rows.map(row => [row.background.topLeftRadius > 0, row.background.bottomLeftRadius > 0]), [[true, true]]);
    }

    Component {
        id: notedRows

        SettingRows {
            readonly property var switches: [row]
            width: 300
            SwitchRow { id: row; title: "Beta"; on: false }
            Note { text: "About it" }
        }
    }

    Component { id: areas; ScrollArea { width: 100; height: 100 } }

    function test_readingWithPageKeys() {
        const area = make(areas, { contentHeight: 214 });
        verify(!area.pageKey(Qt.Key_Down, Qt.NoModifier));
        verify(!area.pageKey(Qt.Key_PageDown, Qt.ControlModifier));
        compare(area.contentY, 0);
        verify(area.pageKey(Qt.Key_PageDown, Qt.NoModifier));
        verify(area.contentY > 0 && area.contentY < area.height);
        verify(area.pageKey(Qt.Key_PageDown, Qt.NoModifier));
        compare(area.contentY, 114);
        verify(area.pageKey(Qt.Key_PageUp, Qt.NoModifier));
        verify(area.pageKey(Qt.Key_PageUp, Qt.NoModifier));
        compare(area.contentY, 0);
    }

    function test_aPixelTooMuchIsNotScrolled_data() {
        return [{ tag: "fits", height: 100, scrolls: false }, { tag: "a pixel", height: 101, scrolls: false }, { tag: "more", height: 102, scrolls: true }];
    }

    function test_aPixelTooMuchIsNotScrolled(data) {
        const area = make(areas, { contentHeight: data.height });
        compare(shownParts(area, "ScrollBar").length, data.scrolls ? 1 : 0);
    }

    Component {
        id: carousels

        Carousel {
            width: 400
            label: "Slides"
            slides: [
                Component { Note { text: "First" } },
                Component { Note { text: "A longer text on the second slide, which takes more than one line in here" } },
                Component { Note { text: "Third" } }
            ]
        }
    }

    function cleanup() {
        Theme.windowSize = Qt.size(800, 640);
        Theme.reducedMotion = false;
    }

    function test_thePageEndsAtTheBottomWithoutButtons() {
        const page = make(pages);
        const area = parts(page, "ScrollArea")[0];
        const end = () => area.mapToItem(page, 0, area.height).y;
        verify(end() < page.height - 44);
        page.hasFooter = false;
        waitForRendering(page);
        compare(end(), page.height);
    }

    // Whoever wants no motion still sees where they were taken, but nothing fades.
    function test_aRowIsPointedOutWithoutFading_data() {
        return [{ tag: "motion", reduced: false }, { tag: "reduced", reduced: true }];
    }

    function test_aRowIsPointedOutWithoutFading(data) {
        const page = make(pages);
        const area = parts(page, "ScrollArea")[0];
        const shade = parts(area, "QQuickItem").find(item => item.objectName === "shade");
        const seen = [];
        shade.darknessChanged.connect(() => seen.push(shade.darkness));
        Theme.reducedMotion = data.reduced;
        area.pointOut(page.field);
        tryCompare(shade, "darkness", 0.5);
        tryCompare(shade, "darkness", 0);
        Theme.reducedMotion = false;
        const steps = seen.filter(darkness => darkness > 0 && darkness < 0.5);
        compare(steps.length === 0, data.reduced);
    }

    function test_theTitleAndTheButtonsStay() {
        const page = make(pages);
        const title = shownParts(page, "LineText")[0];
        const buttons = parts(page.foot, "ActionButton");
        const places = () => [title, ...buttons].map(middle);
        const before = places();
        compare(middle(title).y, 32);
        page.last.forceActiveFocus(Qt.TabFocusReason);
        verify(page.contentY > 0);
        compare(places(), before);
        page.foot.errorText = "The settings could not be saved.";
        waitForRendering(page);
        compare(places(), before, "an error goes above the buttons");
        verifyInside(parts(page.foot, "Note")[0], page);
        page.title = "A title that is much too long for the width of this page";
        compare(middle(title).y, before[0].y);
        verify(title.truncated);
    }

    Component {
        id: places

        Item {
            property Item target

            function takeFocus() {
                target?.forceActiveFocus();
            }

            function flash() {}
        }
    }

    function test_aPageTakesTheFocusWhereItIsNeeded() {
        const page = make(pages);
        page.takeFocus();
        verify(shownParts(page, "LineText")[0].activeFocus, "the title is read first");
        page.initialFocus = page.last;
        page.takeFocus();
        verify(page.last.activeFocus);
        verify(page.scrollArea.contentY > 0);
        // A place that is off doesn't take it.
        page.initialFocus = null;
        page.last.focus = false;
        test.forceActiveFocus();
        const place = target => createTemporaryObject(places, page.last.parent, { target });
        page.places = { "off": place(null), "on": place(page.last) };
        page.goTo("off");
        page.takeFocus();
        verify(shownParts(page, "LineText")[0].activeFocus);
        page.goTo("on");
        page.takeFocus();
        verify(page.last.activeFocus);
    }

    function test_theButtonsAskThePage() {
        const page = make(pages);
        const [cancelled, saved] = [spy(page.foot, "cancelRequested"), spy(page.foot, "saveRequested")];
        const [cancel, save] = parts(page.foot, "ActionButton");
        mouseClick(cancel);
        mouseClick(save);
        page.foot.canSave = false;
        mouseClick(save);
        compare([cancelled.count, saved.count], [1, 1]);
    }

    function test_nothingCanBeChangedWhileItIsLocked() {
        const page = make(pages);
        page.field.focusInput();
        keyClick("a");
        page.locked = true;
        keyClick("b");
        mouseClick(page.field, 50, 40);
        keyClick("c");
        page.focusTitle();
        keyClick(Qt.Key_Tab);
        keyClick("d");
        compare(page.field.value, "a");
        compare(page.field.enabled, true, "it looks the same");
        page.locked = false;
        mouseClick(page.field, 50, 40);
        keyClick("e");
        compare(page.field.value, "ae");
    }

    function test_theMarginsFollowTheWindow() {
        const page = make(pages);
        const left = () => page.field.mapToItem(page, 0, 0).x;
        compare([left(), page.field.width], [8, 400 - 32]);
        Theme.windowSize = Qt.size(640, 480);
        tryVerify(() => left() === 4 && page.field.width === 400 - 20);
    }

    function test_theCarouselListensToKeysAndButtons() {
        Theme.reducedMotion = true;
        const carousel = make(carousels);
        const [previous, next] = parts(carousel, "IconButton");
        compare([previous.Accessible.name, next.Accessible.name], ["Previous slide", "Next slide"]);
        verify(!previous.enabled && next.enabled);
        const height = carousel.implicitHeight;
        next.forceActiveFocus(Qt.TabFocusReason);
        keyClick(Qt.Key_Return);
        compare(carousel.current, 1);
        compare(carousel.implicitHeight, height, "all slides are as high as the highest");
        verify(previous.enabled);
        keyClick(Qt.Key_Right);
        compare(carousel.current, 2);
        compare(carousel.implicitHeight, height);
        verify(!next.enabled);
        verify(carousel.activeFocus, "the keys still work");
        keyClick(Qt.Key_Right);
        compare(carousel.current, 2);
        keyClick(Qt.Key_Left);
        compare(carousel.current, 1);
        const dots = parts(carousel, "BaseButton").filter(button => button.Accessible.name.startsWith("Go to"));
        compare(dots.map(dot => dot.Accessible.name), ["Go to slide 1", "Go to slide 2", "Go to slide 3"]);
        mouseClick(dots[0]);
        compare(carousel.current, 0);
        compare(carousel.implicitHeight, height);
        verifySameLine([...dots, previous, next]);
    }
}
