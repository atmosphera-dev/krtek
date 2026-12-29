// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

ControlCase {
    id: test

    name: "Notices"

    readonly property string longText: "Far too long for four lines. ".repeat(20)

    Component { id: notice; NoticeBox { width: 296 } }
    Component { id: strongText; StrongText { width: 200; text: "<b>Take &lt;care&gt;</b>, and read all of this text before you go on" } }
    Component { id: busyBar; BusyBar { width: 200 } }
    Component { id: progressBar; ProgressBar { width: 200; description: "Download" } }
    Component { id: spinner; Spinner {} }

    function cleanup() {
        Theme.windowSize = Qt.size(800, 640);
        Theme.reducedMotion = false;
    }

    function test_fitsIntoItsSlot_data() {
        return [{ tag: "large", size: Qt.size(800, 640), width: 296 }, { tag: "small", size: Qt.size(640, 480), width: 248 }];
    }

    function test_fitsIntoItsSlot(data) {
        Theme.windowSize = data.size;
        const box = make(notice, { width: data.width, title: longText, text: longText, actionText: "Add time", inProgress: true });
        verify(box.implicitHeight + 4 <= Theme.noticeHeight, box.implicitHeight);
        const [title, message] = [parts(box, "LineText")[0], parts(box, "MarkedText")[0]];
        compare([title.lineCount, message.lineCount], [1, 4]);
        verify(title.truncated && message.truncated);
        for (const part of [title, message, parts(box, "TextButton")[0], parts(box, "BusyBar")[0]])
            verifyInside(part, box);
        compare(shownParts(box, "Icon").length, Theme.compact ? 0 : 1);
    }

    function test_wordsInBoldAreBold() {
        const box = make(strongText);
        const words = shownParts(box, "WordPiece");
        compare(words.slice(0, 4).map(word => word.text), ["Take", "<care>", ",", "and"]);
        compare(words.slice(0, 4).map(word => word.look === Theme.strongText), [true, true, false, false]);
        verify(Qt.colorEqual(words[1].color, Theme.ink) && Qt.colorEqual(words[3].color, Theme.value));
        // Bold letters are wider, which one can only see in the picture and in the width.
        const plain = make(strongText, { text: "Take" });
        verify(words[0].implicitWidth > shownParts(plain, "WordPiece")[0].implicitWidth + 0.5);
        compare(box.Accessible.name, "Take <care>, and read all of this text before you go on");
        // It takes as many lines as a text does, and none is wider than its place.
        compare(box.implicitHeight % 20, 0);
        verify(box.implicitHeight >= 40);
        for (const word of words)
            verifyInside(word, box);
        // The comma belongs to its word.
        fuzzyCompare(words[2].mapToItem(box, 0, 0).x, words[1].mapToItem(box, 0, 0).x + words[1].width, 0.01);
    }

    function test_aTextWithoutSpacesBreaks() {
        const box = make(strongText, { width: 60, text: "Wordwithoutanyspaceinit" });
        verifyInside(shownParts(box, "WordPiece")[0], box);
        verify(box.implicitHeight > 20);
        // Also one that is only bold in part.
        const mixed = make(strongText, { width: 60, text: "<b>Wordwithoutanyspaceinit</b>more" });
        const pieces = shownParts(mixed, "WordPiece");
        compare(pieces.map(piece => piece.text), ["Wordwithoutanyspaceinit", "more"]);
        for (const piece of pieces)
            verifyInside(piece, mixed);
    }

    function test_aDotTakesThePlaceOfTheIcon() {
        const box = make(notice, { title: "Update", dotted: true, iconColor: Theme.hatYellow });
        compare(shownParts(box, "Icon").length, 0);
        const dots = shownParts(box, "Dot");
        compare([dots.length, dots[0].width, dots[0].color], [1, 10, Theme.hatYellow]);
        Theme.windowSize = Qt.size(640, 480);
        tryVerify(() => shownParts(box, "Dot").length === 0);
    }

    function test_aLinkCanSayMoreThanItsText() {
        const box = make(notice, { title: "Update", marked: true, text: "<a href=\"a\">Click here</a>", linkName: "Opens the download page" });
        const message = parts(box, "MarkedText")[0];
        compare([message.Accessible.name, message.Accessible.description], ["Click here", "Opens the download page"]);
        compare(box.spokenText, "Click here");
    }

    function test_theActionAndTheLinkWorkWithTheKeyboard() {
        const box = make(notice, { title: "Blocking", marked: true, text: "Turn off <a href=\"a\">Lockdown mode</a> &amp; go on.", actionText: "Go" });
        const action = spy(box, "actionRequested");
        const link = spy(box, "linkActivated");
        const message = parts(box, "MarkedText")[0];
        compare(message.Accessible.name, "Turn off Lockdown mode & go on.");
        message.forceActiveFocus(Qt.TabFocusReason);
        verify(ringOf(message).visible);
        keyClick(Qt.Key_Return);
        compare(link.signalArguments[0][0], "a");
        keyClick(Qt.Key_Tab);
        keyClick(Qt.Key_Return);
        compare(action.count, 1);
        box.actionEnabled = false;
        mouseClick(parts(box, "TextButton")[0]);
        compare(action.count, 1);
    }

    function test_aLinkThatIsGoneCanNotBePressed() {
        const box = make(notice, { title: "Blocking", marked: true, text: "<a href=\"a\">Lockdown mode</a>" });
        const link = spy(box, "linkActivated");
        const message = parts(box, "MarkedText")[0];
        message.forceActiveFocus(Qt.TabFocusReason);
        box.text = "Connected";
        verify(message.activeFocus);
        for (const key of [Qt.Key_Return, Qt.Key_Enter, Qt.Key_Space])
            keyClick(key);
        message.Accessible.pressAction();
        compare(link.count, 0);
        box.text = "<a href=\"a\">Lockdown mode</a>";
        keyClick(Qt.Key_Space);
        message.Accessible.pressAction();
        compare(link.count, 2);
    }

    function test_textFromOutsideIsNotRead() {
        const box = make(notice, { title: "<b>Bold</b>", text: "<a href=\"a\">Link</a>" });
        const message = parts(box, "MarkedText")[0];
        compare(message.textFormat, Text.PlainText);
        verify(!message.activeFocusOnTab);
        compare(message.Accessible.name, "<a href=\"a\">Link</a>");
        compare(parts(box, "LineText")[0].textFormat, Text.PlainText);
    }

    function test_theBarMovesUnlessMotionIsReduced() {
        const bar = make(busyBar).children[1];
        const start = bar.x;
        tryVerify(() => bar.x !== start);
        Theme.reducedMotion = true;
        compare(bar.x, (200 - bar.width) / 2);
        compare(bar.width, 84);
    }

    function test_theSpinnerTurnsUnlessMotionIsReduced() {
        Theme.reducedMotion = true;
        const still = make(spinner);
        wait(50);
        compare(still.rotation, 0);
        Theme.reducedMotion = false;
        tryVerify(() => still.rotation !== 0);
    }

    function test_theProgressIsReadAndDrawn() {
        const bar = make(progressBar, { progress: 0.25 });
        const done = bar.children[0];
        compare(done.width, 50);
        compare(bar.Accessible.name, "Download");
        compare(bar.Accessible.description, "25%");
        bar.progress = 7;
        tryCompare(done, "width", 200);
    }
}
