// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "app-info.h"
#include "file-chooser.h"
#include "home.h"
#include "links.h"
#include "network-calls.h"
#include "service-switch.h"
#include "versions.h"

namespace krtek::app {

struct SessionOptions {
    service::ClientOptions client{};
    // Asks whether the service is turned off.
    QStringList serviceCommand = ServiceSwitch::systemctl;
    Links::Fallback openLink = Links::xdgOpen;
    QString pingProgram = QStringLiteral("ping");
    Account::Clock clock = &QDateTime::currentDateTimeUtc;
    // Hidden for so long, the window goes back to its first page.
    std::chrono::milliseconds resetDelay = std::chrono::minutes(2);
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
    Connection connection;
    PolicySaver policySaver;
    WireGuard wireGuard;
    NetworkCalls networkCalls;
    Home home;
    Versions versions;
    Links links;
    FileChooser fileChooser;
    ServiceSwitch serviceSwitch;

    // The user has come back to the window.
    void onWindowActive();

private:
    void connectAtStart();
    const SessionOptions options;
};

} // namespace krtek::app
