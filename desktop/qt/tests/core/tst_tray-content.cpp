// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/tray-content.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::desktop;
using enum krtek::tunnel::Phase;

namespace {

tunnel::State at(tunnel::Phase phase, const QString &city = {}, const QString &country = {}) {
    tunnel::State state{.phase = phase};
    if (!country.isEmpty())
        state.relay = {.location = tunnel::Location{.country = country, .city = city}};
    return state;
}

} // namespace

class TrayContentTest : public QObject {
    Q_OBJECT

private slots:
    // The lock is for those who want no colors. It is about both connections.
    void closesTheLockWhenSomethingIsConnected() {
        using home::Status;
        const auto frame = [](Status mullvad, Status wireGuard) {
            return lockFrame({.home = {.known = true, .mullvad = mullvad, .wireGuard = wireGuard}});
        };
        constexpr int open = 1;
        constexpr int closed = 9;
        constexpr int blocking = 10;
        QCOMPARE(frame(Status::Disconnected, Status::Disconnected), open);
        QCOMPARE(frame(Status::Connected, Status::Disconnected), closed);
        QCOMPARE(frame(Status::Disconnected, Status::Connected), closed);
        QCOMPARE(frame(Status::Connected, Status::Error), closed);
        QCOMPARE(frame(Status::Disconnected, Status::Error), open);
        QCOMPARE(frame(Status::Disconnected, Status::Connecting), blocking);
        QCOMPARE(frame(Status::Connecting, Status::Connected), blocking);
        QCOMPARE(frame(Status::Disconnecting, Status::Disconnected), blocking);
        QCOMPARE(frame(Status::Blocked, Status::Connected), blocking);
        QCOMPARE(frame(Status::Error, Status::Disconnected), open);
        // Lockdown mode blocks as well, also when nobody can say anything about the rest.
        const tunnel::State lockedDown{.phase = Disconnected, .lockedDown = true};
        QCOMPARE(lockFrame({.home = {.known = true}, .tunnel = lockedDown}), blocking);
        QCOMPARE(lockFrame({.tunnel = lockedDown}), blocking);
        QCOMPARE(lockFrame({}), open);
        // Mullvad can say what it wants while nothing is blocked.
        for (const auto mullvad : {Status::Blocked, Status::Connecting, Status::Connected})
            QCOMPARE(lockFrame({.home = {.known = true,
                                         .mullvad = mullvad,
                                         .tableProblem = networks::MullvadTableProblem::Refused},
                                .tunnel = lockedDown}),
                     open);
    }

    void namesThePictures() {
        QCOMPARE(lockFile(9, false), u"lock-9_white.png"_s);
        QCOMPARE(lockFile(10, true), u"lock-10_white_notification.png"_s);
    }

    void knowsNothingOfTheTunnelWithoutAService() {
        QCOMPARE(tunnelForTray(true, at(Connected), true), at(Connected));
        QCOMPARE(tunnelForTray(false, at(Connected), false), at(Disconnected));
        QVERIFY(tunnelForTray(false, at(Connected), true).lockedDown);
    }

    void saysTheSameAsTheWindow() {
        const auto text = [this](const tunnel::State &tunnel,
                                 home::Status wireGuard = home::Status::Disconnected) {
            return trayTooltip({.home = {.known = true,
                                         .mullvad = home::mullvadStatus(tunnel),
                                         .wireGuard = wireGuard},
                                .tunnel = tunnel},
                               m_catalog);
        };
        const auto sweden = at(Connected, u"Gothenburg"_s, u"Sweden"_s);
        QCOMPARE(trayTooltip({}, m_catalog), u"Disconnected from system service"_s);
        QCOMPARE(text(at(Disconnected)), u"Disconnected"_s);
        QCOMPARE(text(at(Connecting)), u"Connecting... - Mullvad"_s);
        QCOMPARE(text(at(Connected, {}, u"Sweden"_s)), u"Connected - Mullvad - Sweden"_s);
        QCOMPARE(text(sweden), u"Connected - Mullvad - Gothenburg, Sweden"_s);
        QCOMPARE(text(sweden, home::Status::Connected),
                 u"Connected - Mullvad + WireGuard - Gothenburg, Sweden"_s);
        QCOMPARE(text(at(Disconnected), home::Status::Connected), u"Connected - WireGuard"_s);
        m_catalog.setLanguage(u"de"_s);
        QCOMPARE(text(sweden), u"Verbunden - Mullvad - Göteborg, Schweden"_s);
        m_catalog.setLanguage(u"en"_s);
    }

    void offersWhatIsPossible() {
        const home::HomeState known{.known = true};
        const auto menu = [this](const TrayState &state) { return trayMenu(state, m_catalog); };
        const auto enabled = [&](const TrayState &state) {
            QStringList texts;
            for (const auto &item : menu(state)) {
                if (item.enabled && item.action != TrayAction::Separator)
                    texts << item.text;
            }
            return texts;
        };
        QStringList texts;
        for (const auto &item : menu({.home = known, .loggedIn = true}))
            texts << item.text;
        QCOMPARE(texts, (QStringList{u"Open Krtek"_s,
                                     {},
                                     u"Connect"_s,
                                     u"Reconnect"_s,
                                     u"Disconnect"_s,
                                     {},
                                     u"Quit"_s}));
        QCOMPARE(enabled({.home = known, .loggedIn = true}),
                 (QStringList{u"Open Krtek"_s, u"Connect"_s, u"Quit"_s}));
        QCOMPARE(enabled({}), (QStringList{u"Open Krtek"_s, u"Quit"_s}));
        QCOMPARE(enabled({known, true, at(Connected)}),
                 (QStringList{u"Open Krtek"_s, u"Reconnect"_s, u"Disconnect"_s,
                              u"Disconnect & quit"_s}));
        // The command line can block the internet without a login.
        QCOMPARE(enabled({known, false, at(tunnel::Phase::Error)}),
                 (QStringList{u"Open Krtek"_s, u"Disconnect"_s, u"Disconnect & quit"_s}));
    }

private:
    Catalog m_catalog;
};

QTEST_GUILESS_MAIN(TrayContentTest)
#include "tst_tray-content.moc"
