// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import QtTest
import Krtek.Ui

ControlCase {
    name: "Warning"

    Component {
        id: examples

        ColumnLayout {
            width: 300
            Group {
                ReadingRow { glyph: "lock"; text: "Access to all devices. ".repeat(5) }
            }
            WarningCard {
                title: "An irreversible action. ".repeat(5)
                BulletList {
                    texts: ["Consequence. ".repeat(6)]
                    pointColor: Theme.nosePink
                }
            }
        }
    }

    function test_wrappingAndReadingOrder() {
        const page = make(examples);
        const [row, title, consequence] = shownParts(page, "UiText");
        const [subject, warning] = shownParts(page, "Icon");
        const [card] = shownParts(page, "WarningCard");
        for (const label of [row, title, consequence]) {
            verify(label.lineCount > 1);
            compare(label.Accessible.name, label.text);
            verifyInside(label, page);
        }
        compare(helper.role(row), Accessible.ListItem);
        compare(helper.role(title), Accessible.StaticText);
        verifySameLine([subject, row]);
        verifySameLine([warning, title]);
        verifyInside(title, card);
        verifyInside(consequence, card);
        verify(title.mapToItem(card, 0, title.height).y < consequence.mapToItem(card, 0, 0).y);
    }
}
