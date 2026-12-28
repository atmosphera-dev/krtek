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
