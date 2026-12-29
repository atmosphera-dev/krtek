// SPDX-License-Identifier: GPL-3.0-or-later
// Nothing may move under the mouse when the state of a connection changes. From
// test/e2e/mocked/main-layout.
#include "app-for-tests.h"

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

constexpr qreal tolerance = 0.5;
const QList<QSize> sizes{{800, 640}, {640, 480}, {1200, 900}};

struct State {
    QString scene;
    QString headline;
    QString line;
    mascot::Picture picture = mascot::Picture::Disconnected;
};

// The ten states of the design in its order, and those with the notices that take the most space.
const QList<State> states{
    {u"first-start"_s, u"Disconnected"_s, u"Sweden, Malmo"_s},
    {u"logged-out-tunnel-connected"_s, u"Connected"_s, u"WireGuard"_s, mascot::Picture::WireGuard},
    {u"tunnel-saved"_s, u"Disconnected"_s, u"Sweden, Malmo"_s},
    {u"connecting"_s, u"Connecting..."_s, u"Mullvad"_s, mascot::Picture::Mullvad},
    {u"both-connected"_s, u"Connected"_s, u"Mullvad + WireGuard"_s, mascot::Picture::Both},
    {u"tunnel-paused"_s, u"Paused"_s, u"WireGuard"_s},
    {u"blocked-with-tunnel"_s, u"Blocked"_s, u"Mullvad"_s, mascot::Picture::FrozenWireGuard},
    {u"tunnel-failed"_s, u"Disconnected"_s, u"Sweden, Malmo"_s, mascot::Picture::WireGuardError},
    {u"out-of-time-with-tunnel"_s, u"Connected"_s, u"WireGuard"_s, mascot::Picture::WireGuard},
    {u"removed-device-with-tunnel"_s, u"Connected"_s, u"WireGuard"_s, mascot::Picture::WireGuard},
    {u"removed-device-blocked"_s, u"Blocked"_s, u"Mullvad"_s, mascot::Picture::Frozen},
    {u"out-of-time-blocked"_s, u"Blocked"_s, u"Mullvad"_s, mascot::Picture::Frozen},
    {u"locked-down"_s, u"Disconnected"_s, u"Sweden, Malmo"_s},
    {u"logged-out-locked-down"_s, u"Disconnected"_s, u"Sweden, Malmo"_s},
    {u"logged-out-blocked"_s, u"Blocked"_s, u"Mullvad"_s, mascot::Picture::Frozen},
    {u"logged-out-locked-down-with-tunnel"_s, u"Connected"_s, u"WireGuard"_s,
     mascot::Picture::WireGuard},
    {u"not-blocked"_s, u"FAILED TO CONNECT"_s, u"Sweden, Malmo"_s, mascot::Picture::Frozen},
    {u"unprotected"_s, u"Not protected"_s, u"Sweden, Malmo"_s},
    {u"logged-out-locked-down-unprotected"_s, u"Not protected"_s, u"Sweden, Malmo"_s},
    {u"tunnel-without-network"_s, u"Waiting for network"_s, u"WireGuard"_s},
    {u"both-connecting"_s, u"Connecting..."_s, u"Mullvad + WireGuard"_s, mascot::Picture::Both},
    {u"connected-with-all-features"_s, u"Connected"_s, u"Mullvad"_s, mascot::Picture::Mullvad},
    {u"long-names"_s, u"Paused"_s, u"WireGuard"_s},
    {u"beta-available"_s, u"Disconnected"_s, u"Sweden, Malmo"_s},
    {u"unsupported-version"_s, u"Disconnected"_s, u"Sweden, Malmo"_s},
    {u"close-to-expiry"_s, u"Disconnected"_s, u"Sweden, Malmo"_s},
};

QRectF placeOf(const QQuickItem *item) {
    return item->mapRectToScene(QRectF({}, item->size()));
}

using Layout = QMap<QString, QRectF>;

// Where everything is that can be clicked or that the eye rests on.
Layout measure(AppForTests &app) {
    Layout layout;
    const auto rows = app.items(u"BaseRow"_s);
    for (int i = 0; i < rows.size(); ++i)
        layout.insert(u"row %1"_s.arg(i), placeOf(rows.at(i)));
    const auto switches = app.items(u"SwitchTrack"_s);
    for (int i = 0; i < switches.size(); ++i)
        layout.insert(u"switch %1"_s.arg(i), placeOf(switches.at(i)));
    layout.insert(u"gear"_s, placeOf(app.control(u"Settings"_s, QAccessible::Button)));
    for (const auto &name : {u"mascot"_s, u"headline"_s, u"line"_s, u"notice-slot"_s})
        layout.insert(name, placeOf(app.item(name)));
    // As wide as its text, so only the corner that it grows from counts.
    auto account = placeOf(app.items(u"AccountButton"_s).value(0));
    account.setWidth(0);
    layout.insert(u"account"_s, account);
    return layout;
}

void compareLayouts(const Layout &actual, const Layout &expected, const QString &what) {
    QCOMPARE(actual.keys(), expected.keys());
    for (const auto &[name, place] : expected.asKeyValueRange()) {
        const auto now = actual.value(name);
        const qreal moved =
            std::max({qAbs(now.left() - place.left()), qAbs(now.top() - place.top()),
                      qAbs(now.width() - place.width()), qAbs(now.height() - place.height())});
        QVERIFY2(moved <= tolerance,
                 qPrintable(u"%1: %2 moved by %3"_s.arg(what, name).arg(moved)));
    }
}

void checkInside(const QQuickItem *inner, const QQuickItem *outer, const QString &what) {
    const auto room = placeOf(outer).adjusted(-tolerance, -tolerance, tolerance, tolerance);
    QVERIFY2(room.contains(placeOf(inner)), qPrintable(what));
}

} // namespace

class MainLayoutTest : public QObject {
    Q_OBJECT

private slots:
    void showsEveryState() {
        AppForTests app;
        for (const auto &state : states) {
            app.showScene(state.scene);
            const auto headline = app.item(u"headline"_s)->property("text").toString();
            QVERIFY2(headline == state.headline, qPrintable(state.scene + u": "_s + headline));
            const auto line = app.item(u"line"_s)->property("text").toString();
            QVERIFY2(line == state.line, qPrintable(state.scene + u": "_s + line));
            const auto picture = app.item(u"mascot"_s)->property("destination");
            QCOMPARE(picture.value<mascot::Picture>(), state.picture);
        }
    }

    void keepsEverythingInPlace() {
        AppForTests app;
        for (const auto &size : sizes) {
            app.resize(size);
            app.showScene(states.first().scene);
            const auto expected = measure(app);
            QCOMPARE(expected.size(), 7 + 2 + 6);
            for (const auto &state : states) {
                app.showScene(state.scene);
                compareLayouts(measure(app), expected, state.scene);
                if (QTest::currentTestFailed())
                    return;
            }
        }
    }

    void hasTheSizesOfTheDesign() {
        AppForTests app(u"both-connected"_s);
        app.resize(sizes.first());
        const auto layout = measure(app);
        // From spec.md, sections 3 and 5.
        QCOMPARE(layout[u"row 0"_s], QRectF(353, 115, 422, 56));
        QCOMPARE(layout[u"switch 0"_s], QRectF(715, 127, 52, 32));
        QCOMPARE(layout[u"switch 1"_s], QRectF(715, 425, 52, 32));
        QCOMPARE(layout[u"gear"_s], QRectF(22, 592, 28, 28));
        QCOMPARE(layout[u"account"_s], QRectF(64, 588, 0, 36));
        QCOMPARE(layout[u"mascot"_s], QRectF(24, 89, 296, 216));
        app.resize({640, 480});
        const auto small = measure(app);
        QCOMPARE(small[u"gear"_s], QRectF(12, 440, 28, 28));
        QCOMPARE(small[u"account"_s].topLeft(), QPointF(48, 436));
        QCOMPARE(small[u"mascot"_s].height(), 142);
    }

    void cutsNothingOffAndOverlapsNothing() {
        AppForTests app;
        for (const auto &size : sizes) {
            app.resize(size);
            for (const auto &state : states) {
                app.showScene(state.scene);
                const QString what = u"%1 at %2"_s.arg(state.scene).arg(size.width());
                QVERIFY2(!app.item(u"headline"_s)->property("truncated").toBool(),
                         qPrintable(what));
                auto *slot = app.item(u"notice-slot"_s);
                for (auto *box : app.items(u"NoticeBox"_s))
                    checkInside(box, slot, what + u": the notice"_s);
                for (auto *button : app.items(u"TextButton"_s))
                    checkInside(button, slot, what + u": the button of the notice"_s);
                checkInside(app.items(u"AccountButton"_s).first(),
                            app.items(u"StatusColumn"_s).first(), what + u": the account"_s);
                auto *area = app.items(u"ScrollArea"_s).first();
                QVERIFY2(area->property("contentHeight").toReal() <= area->height(),
                         qPrintable(what + u": the page scrolls"_s));
                if (QTest::currentTestFailed())
                    return;
            }
        }
    }

    // Texts that warn, or that say what to do, have to be there to their end.
    void showsAllOfTheNoticesWithAButton() {
        AppForTests app;
        for (const auto &size : sizes) {
            app.resize(size);
            for (const auto &scene :
                 {u"out-of-time"_s, u"removed-device"_s, u"removed-device-blocked"_s,
                  u"locked-down"_s, u"logged-out-locked-down"_s, u"logged-out-blocked"_s,
                  u"logged-out-locked-down-with-tunnel"_s,
                  u"logged-out-locked-down-unprotected"_s}) {
                app.showScene(scene);
                for (auto *text : app.item(u"notice-slot"_s)->findChildren<QQuickItem *>()) {
                    if (text->isVisible() && text->inherits("QQuickText"))
                        QVERIFY2(!text->property("truncated").toBool(),
                                 qPrintable(u"%1 at %2: %3"_s.arg(scene)
                                                .arg(size.width())
                                                .arg(text->property("text").toString())));
                }
            }
        }
    }

    void aLongValueGivesWayToTheTitle() {
        AppForTests app(u"long-names"_s);
        for (const auto &size : sizes) {
            app.resize(size);
            for (auto *texts : app.items(u"RowTexts"_s)) {
                auto *title = texts->findChild<QQuickItem *>(u"title"_s);
                QVERIFY(title);
                QVERIFY2(!title->property("truncated").toBool(),
                         qPrintable(title->property("text").toString()));
            }
        }
    }

    void keepsTheLeftColumnInPlaceOnEveryPage() {
        AppForTests app(u"both-connected"_s);
        for (const auto &size : sizes) {
            app.resize(size);
            const auto leftColumn = [&app] {
                auto layout = measure(app);
                layout.removeIf([](const auto &entry) {
                    return entry.key().startsWith(u"row") || entry.key().startsWith(u"switch");
                });
                return layout;
            };
            const auto expected = leftColumn();
            QRectF back;
            for (const auto &name : {u"Active features"_s, u"Connection details"_s,
                                     u"Routed ranges"_s, u"Settings"_s, u"Account settings"_s}) {
                app.click(name);
                QTRY_COMPARE(app.items(u"Page"_s).size(), 1);
                QTRY_VERIFY(app.route() != Route::Main);
                compareLayouts(leftColumn(), expected, name);
                const auto place = placeOf(app.control(u"Back"_s));
                if (back.isNull())
                    back = place;
                QCOMPARE(place, back);
                app.click(u"Back"_s);
                QTRY_COMPARE(app.route(), Route::Main);
                if (QTest::currentTestFailed())
                    return;
            }
        }
    }
};

QTEST_MAIN(MainLayoutTest)
#include "tst_main-layout.moc"
