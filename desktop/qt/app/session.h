// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account-navigation.h"
#include "app-info.h"
#include "apps.h"
#include "autostart-file.h"
#include "desktop/log-collector.h"
#include "file-chooser.h"
#include "home.h"
#include "links.h"
#include "location-choice.h"
#include "matching-servers.h"
#include "mullvad-settings.h"
#include "network-calls.h"
#include "overrides-import.h"
#include "parent-window.h"
#include "quit.h"
#include "service-switch.h"
#include "start-up.h"
#include "versions.h"

namespace krtek::app {

struct SessionOptions {
    service::ClientOptions client{};
    // Asks whether the service is turned off.
    QStringList serviceCommand = ServiceSwitch::systemctl;
    Links::Fallback openLink = Links::xdgOpen;
    Quit::EndApp endApp = &QCoreApplication::quit;
    QString pingProgram = QStringLiteral("ping");
    // Outside of the tunnel.
    Apps::Options apps{};
    // Collects the logs.
    QString reportProgram = QStringLiteral("krtek-problem-report");
    Account::Clock clock = &QDateTime::currentDateTimeUtc;
    // Hidden for so long, the window goes back to its first page.
    std::chrono::milliseconds resetDelay = std::chrono::minutes(2);
    // How long the result of a login stays on the screen.
    std::chrono::milliseconds loginResultTime = std::chrono::seconds(1);
    // So long "Verifying voucher..." can be read at least.
    std::chrono::milliseconds leastVoucherTime = std::chrono::milliseconds(500);
    // How long the result of an import of server addresses stays on the screen.
    std::chrono::milliseconds importResultTime = std::chrono::seconds(10);
    // At least this long the user sees that a way to the API is tested, and this long what came of it.
    std::chrono::milliseconds leastApiTestTime = std::chrono::milliseconds(500);
    std::chrono::milliseconds apiResultTime = std::chrono::seconds(5);
    // Then a method that works is saved.
    std::chrono::milliseconds apiReachableTime = std::chrono::milliseconds(1500);
    QString version = productVersion();
    QString changes = Versions::writtenChanges();
    // Then the app never connects by itself.
    bool isDevelopment = versions::isDevelopment(productVersion());
};

// Everything behind the window, from start to end of the app. Each part gets the ones that it needs, and
// none knows the session. Pages get their controller from `pageKind()`.
struct Session {
    Session(const Catalog &catalog, Preferences &preferences, SessionOptions options = {});

    const Catalog &catalog;
    Preferences &preferences;

    service::DaemonClient client;
    service::ServiceState service;
    Navigation navigation;
    Account account;
    AccountNavigation accountNavigation;
    Connection connection;
    MullvadSettings mullvadSettings;
    MatchingServers matchingServers;
    LocationChoice locationChoice;
    OverridesImport overridesImport;
    PolicySaver policySaver;
    WireGuard wireGuard;
    NetworkCalls networkCalls;
    Home home;
    Quit quit;
    AutostartFile autostart;
    StartUp startUp;
    Versions versions;
    ParentWindow parentWindow;
    Links links;
    FileChooser fileChooser;
    Apps apps;
    desktop::LogCollector logCollector;
    ServiceSwitch serviceSwitch;

    // The user has come back to the window.
    void onWindowActive();

    const SessionOptions options;

private:
    ClaimWindow claimWindow() const;
    void connectAtStart();
};

} // namespace krtek::app
