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
    void showsWhatMullvadDoes() {
        QCOMPARE(trayFrame(at(Connected)), 9);
        QCOMPARE(trayFrame(at(Connecting)), 10);
        QCOMPARE(trayFrame(at(Disconnecting)), 10);
        QCOMPARE(trayFrame(at(Disconnected)), 1);
        QCOMPARE(trayFrame({.phase = Disconnected, .lockedDown = true}), 10);
        auto error = at(tunnel::Phase::Error);
        QCOMPARE(trayFrame(error), 10);
        error.error.blockingError = tunnel::FirewallError();
        QCOMPARE(trayFrame(error), 1);
    }

    void namesThePictures() {
        QCOMPARE(trayIconFile(1, false, false), u"lock-1.png"_s);
        QCOMPARE(trayIconFile(9, true, false), u"lock-9_white.png"_s);
        QCOMPARE(trayIconFile(10, false, true), u"lock-10_notification.png"_s);
        QCOMPARE(trayIconFile(10, true, true), u"lock-10_white_notification.png"_s);
    }

    void knowsNothingOfTheTunnelWithoutAService() {
        QCOMPARE(tunnelForTray(true, at(Connected), true), at(Connected));
        QCOMPARE(tunnelForTray(false, at(Connected), false), at(Disconnected));
        QCOMPARE(trayFrame(tunnelForTray(false, at(Connected), true)), 10);
    }

    void saysWhatMullvadDoes() {
        const auto text = [this](const tunnel::State &tunnel, bool hasService = true) {
            return trayTooltip({.hasService = hasService, .tunnel = tunnel}, m_catalog);
        };
        QCOMPARE(text(at(Connected), false), u"Disconnected from system service"_s);
        QCOMPARE(text(at(Disconnected)), u"Disconnected"_s);
        QCOMPARE(text(at(Disconnecting)), u"Disconnecting"_s);
        QCOMPARE(text(at(Connecting)), u"Connecting"_s);
        QCOMPARE(text(at(Connecting, {}, u"Sweden"_s)), u"Connecting. Sweden"_s);
        QCOMPARE(text(at(Connected)), u"Connected"_s);
        QCOMPARE(text(at(Connected, u"Gothenburg"_s, u"Sweden"_s)),
                 u"Connected. Gothenburg, Sweden"_s);
        QCOMPARE(text(at(tunnel::Phase::Error)), u"Krtek"_s);
        m_catalog.setLanguage(u"de"_s);
        QCOMPARE(text(at(Connected, u"Gothenburg"_s, u"Sweden"_s)),
                 u"Verbunden. Göteborg, Schweden"_s);
        m_catalog.setLanguage(u"en"_s);
    }

    void offersWhatIsPossible() {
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
        for (const auto &item : menu({.hasService = true, .loggedIn = true}))
            texts << item.text;
        QCOMPARE(texts, (QStringList{u"Open Krtek"_s,
                                     {},
                                     u"Connect"_s,
                                     u"Reconnect"_s,
                                     u"Disconnect"_s,
                                     {},
                                     u"Quit"_s}));
        QCOMPARE(enabled({.hasService = true, .loggedIn = true}),
                 (QStringList{u"Open Krtek"_s, u"Connect"_s, u"Quit"_s}));
        QCOMPARE(enabled({}), (QStringList{u"Open Krtek"_s, u"Quit"_s}));
        QCOMPARE(enabled({true, true, at(Connected)}),
                 (QStringList{u"Open Krtek"_s, u"Reconnect"_s, u"Disconnect"_s,
                              u"Disconnect & quit"_s}));
        // The command line can block the internet without a login.
        QCOMPARE(enabled({true, false, at(tunnel::Phase::Error)}),
                 (QStringList{u"Open Krtek"_s, u"Disconnect"_s, u"Disconnect & quit"_s}));
    }

private:
    Catalog m_catalog;
};

QTEST_GUILESS_MAIN(TrayContentTest)
#include "tst_tray-content.moc"
