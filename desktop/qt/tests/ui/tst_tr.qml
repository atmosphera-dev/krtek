// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtTest
import Krtek.Ui

Item {
    Text {
        id: plain
        text: Tr.now.text("", "Cancel")
    }

    Text {
        id: named
        text: Tr.now.text("", "%(amount)d more...", { amount: 3 })
    }

    Text {
        id: days
        property int count: 1
        text: Tr.now.plural("", "1 day", "%d days", count)
    }

    Text {
        id: listed
        text: Tr.now.text("", "%d of %s", [1, "two"])
    }

    Text {
        id: styled
        textFormat: Text.StyledText
        text: Tr.now.styled("device-management", "Remove <em>%(deviceName)s?</em>", { deviceName: "<b>&" })
    }

    TestCase {
        name: "Tr"

        function test_separateTranslatedLead() {
            compare(Tr.now.separateLead(["One.", "Two. Three. Four."], 1), ["One.", "Two.", "Three. Four."]);
            compare(Tr.now.separateLead(["First\u3002Second\u3002"], 0), ["First\u3002", "Second\u3002"]);
            compare(Tr.now.separateLead(["Just one."], 0), ["Just one."]);
            compare(Tr.now.separateLead([], 0), []);
            compare(Tr.now.separateLead(["A. B."], -1), ["A. B."]);
            compare(Tr.now.emphasizeAfterLead("Only <this>."), "Only &lt;this&gt;.");
            compare(Tr.now.emphasizeAfterLead("First. Next & <last>."),
                    "First. " + Tr.now.emphasized("<b>Next &amp; &lt;last&gt;.</b>"));
        }

        function test_findsATextAfterItsLeadWasSeparated() {
            const split = ["One.", "Two. Three.", "Four."];
            compare([0, 1, 2].map(text => Tr.now.lineOf(split, 1, text)), [0, 2, 3]);
            compare(Tr.now.lineOf(split, 1, -1), -1);
            compare([0, 1, 2].map(text => Tr.now.lineOf(split, -1, text)), [0, 1, 2]);
            // As Thai, which has no sign at the end of a sentence.
            compare([0, 1, 2].map(text => Tr.now.lineOf(["One", "Two three", "Four"], 1, text)), [0, 1, 2]);
        }

        function test_separateLastSentence() {
            compare(Tr.now.separateLastSentence("One. Two. Next:"), ["One. Two.", "Next:"]);
            compare(Tr.now.separateLastSentence("First\u3002Second\u3002"), ["First\u3002", "Second\u3002"]);
            compare(Tr.now.separateLastSentence("Just one:"), ["Just one:", ""]);
            compare(Tr.now.separateLastSentence(""), ["", ""]);
        }

        function test_boldTranslatedLead() {
            compare(Tr.now.boldLead("One <two>. Three & four."), "<b>One &lt;two&gt;. </b>Three &amp; four.");
            compare(Tr.now.boldLead("First\u3002Second\u3002"), "<b>First\u3002</b>Second\u3002");
            compare(Tr.now.boldLead("Just one"), "<b>Just one</b>");
            compare(Tr.now.leadLength("One <two>. Three & four."), 11);
            compare(Tr.now.leadLength("Just one"), 8);
        }

        function cleanup() {
            languages.choose("en");
            days.count = 1;
        }

        function test_isEnglishAtFirst() {
            compare(plain.text, "Cancel");
            compare(named.text, "3 more...");
            compare(days.text, "1 day");
            days.count = 5;
            compare(days.text, "5 days");
            compare(listed.text, "1 of two");
        }

        function test_changesTextsThatAreShown() {
            days.count = 5;
            languages.choose("pl");
            compare(plain.text, "Anuluj");
            compare(named.text, "Jeszcze 3");
            compare(days.text, "5 dni");
            languages.choose("en");
            compare(plain.text, "Cancel");
        }

        function test_argumentsAreNoMarkup() {
            compare(styled.text, "Remove <font color=\"" + Theme.ink + "\"><b>&lt;b&gt;&amp;?</b></font>");
        }
    }
}
