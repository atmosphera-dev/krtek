// SPDX-License-Identifier: GPL-3.0-or-later
#include "list-keys.h"

#include <QTest>

using namespace krtek;

namespace {

constexpr auto openKeys = {Qt::Key_Down, Qt::Key_Up, Qt::Key_Return, Qt::Key_Enter, Qt::Key_Space};

DropdownStep highlight(int index) {
    return {DropdownAction::Highlight, index};
}

} // namespace

// The cases of shared-pieces.spec.ts about dropdowns, and those of the other lists.
class ListKeysTest : public QObject {
    Q_OBJECT

private slots:
    void opensWithTheKeysOfAListAndLeavesOthersAlone() {
        for (const auto key : openKeys)
            QCOMPARE(dropdownStep(key, false, 0, 3), DropdownStep{DropdownAction::Open});
        // Escape is about the page while the dropdown is closed.
        QVERIFY(!dropdownStep(Qt::Key_Escape, false, 0, 3));
        QVERIFY(!dropdownStep(Qt::Key_Tab, true, 0, 3));
    }

    void staysInsideTheList() {
        QCOMPARE(dropdownStep(Qt::Key_Down, true, 0, 3), highlight(1));
        QCOMPARE(dropdownStep(Qt::Key_Down, true, 2, 3), highlight(2));
        QCOMPARE(dropdownStep(Qt::Key_Up, true, 0, 3), highlight(0));
        QCOMPARE(dropdownStep(Qt::Key_Home, true, 2, 3), highlight(0));
        QCOMPARE(dropdownStep(Qt::Key_End, true, 0, 3), highlight(2));
    }

    void staysAtTheStartWithoutOptions() {
        for (const auto key : {Qt::Key_Down, Qt::Key_Up, Qt::Key_Home, Qt::Key_End})
            QCOMPARE(dropdownStep(key, true, 0, 0), highlight(0));
    }

    void highlightsTheLastOptionWhenTheOneAfterItIsGone() {
        QCOMPARE(highlightedOption(2, 3), 2);
        QCOMPARE(highlightedOption(2, 1), 0);
        QCOMPARE(highlightedOption(2, 0), 0);
    }

    void choosesOrCloses() {
        QCOMPARE(dropdownStep(Qt::Key_Return, true, 1, 3),
                 (DropdownStep{DropdownAction::Select, 1}));
        QCOMPARE(dropdownStep(Qt::Key_Escape, true, 1, 3), DropdownStep{DropdownAction::Close});
    }

    void opensAboveOnlyWhenItFitsThereAndNotBelow() {
        QCOMPARE(menuPlacement(200, 200, 400), MenuPlacement::Below);
        QCOMPARE(menuPlacement(200, 100, 400), MenuPlacement::Above);
        QCOMPARE(menuPlacement(200, 100, 150), MenuPlacement::Below);
    }

    void findsWhatIsBesideSomeParts() {
        using Spans = QList<Span>;
        QCOMPARE(spansBeside({}, 100), (Spans{{0, 100}}));
        QCOMPARE(spansBeside({{20, 30}, {60, 100}}, 100), (Spans{{0, 20}, {30, 60}}));
        // In any order, one in the other, and side by side.
        QCOMPARE(spansBeside({{50, 60}, {10, 40}, {20, 30}, {60, 70}}, 100),
                 (Spans{{0, 10}, {40, 50}, {70, 100}}));
        QCOMPARE(spansBeside({{0, 100}}, 100), Spans{});
    }

    void aListStopsOrWrapsAtItsEnds() {
        QCOMPARE(rowAfterKey(Qt::Key_Down, 2, 3, ListEnds::Stop), 2);
        QCOMPARE(rowAfterKey(Qt::Key_Down, 2, 3, ListEnds::Wrap), 0);
        QCOMPARE(rowAfterKey(Qt::Key_Up, 0, 3, ListEnds::Stop), 0);
        QCOMPARE(rowAfterKey(Qt::Key_Up, 0, 3, ListEnds::Wrap), 2);
        QCOMPARE(rowAfterKey(Qt::Key_Down, -1, 3, ListEnds::Wrap), 0);
        QCOMPARE(rowAfterKey(Qt::Key_End, 0, 3, ListEnds::Wrap), 2);
        QVERIFY(!rowAfterKey(Qt::Key_Left, 0, 3, ListEnds::Wrap));
    }

    void findsWhatWasTyped() {
        const QStringList options{QStringLiteral("Shadowsocks"), QStringLiteral("SOCKS5 remote"),
                                  QStringLiteral("SOCKS5 local")};
        const auto searched = [&options](int current, const char *typed) {
            return searchedOption(options, current, QString::fromLatin1(typed));
        };
        // Always another one than the present, from there on and around.
        QCOMPARE(searched(0, "s"), 1);
        QCOMPARE(searched(1, "s"), 2);
        QCOMPARE(searched(2, "s"), 0);
        QCOMPARE(searched(0, "socks5 l"), 2);
        QCOMPARE(searched(-1, "S"), 0);
        // And the present one if nothing else fits.
        QCOMPARE(searched(0, "sh"), 0);
        QCOMPARE(searched(1, "x"), 1);
        QCOMPARE(searchedOption({}, -1, QStringLiteral("x")), -1);
    }

    void scrollsAsLittleAsNeeded() {
        QCOMPARE(scrolledToShow(100, 200, 150, 50), 100.0);
        QCOMPARE(scrolledToShow(100, 200, 80, 50), 80.0);
        QCOMPARE(scrolledToShow(100, 200, 280, 50), 130.0);
        QCOMPARE(scrolledToShow(100, 200, 280, 500), 280.0);
    }
};

QTEST_GUILESS_MAIN(ListKeysTest)
#include "tst_list-keys.moc"
