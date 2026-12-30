// SPDX-License-Identifier: GPL-3.0-or-later
#include "session.h"

#include <QLoggingCategory>

namespace krtek::app {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.session")

bool wantsVersionInfo() {
    return qEnvironmentVariable("KRTEK_DISABLE_UPDATE_NOTIFICATION") != u"1";
}

} // namespace

Session::Session(const Catalog &catalog, Preferences &preferences, SessionOptions options)
    : catalog(catalog), preferences(preferences), client(options.client),
      service(client, wantsVersionInfo()), navigation(nullptr, options.resetDelay),
      account(client, service, options.clock),
      accountNavigation(account, navigation, options.loginResultTime),
      connection(client, service, account), mullvadSettings(client),
      matchingServers(client, service), locationChoice(service, mullvadSettings, connection),
      overridesImport(mullvadSettings), policySaver(client, service, navigation),
      wireGuard(service, policySaver), networkCalls(client, service, options.pingProgram),
      home(service, account, connection, wireGuard),
      quit(service, connection, policySaver, options.endApp),
      startUp(client, service, preferences, autostart),
      versions(service, preferences, options.version, options.changes),
      links(client, QDBusConnection::sessionBus(), claimWindow(), options.openLink),
      fileChooser(QDBusConnection::sessionBus(), claimWindow()), apps(options.apps),
      problemReport(options.reportProgram), serviceSwitch(options.serviceCommand),
      options(std::move(options)) {
    using Service = service::ServiceState;
    QObject::connect(&service, &Service::contactChanged, &navigation, [this] {
        navigation.setConnectedToDaemon(service.contact() == Service::Contact::Connected);
    });
    QObject::connect(&service, &Service::connected, &serviceSwitch, &ServiceSwitch::check);
    // Also after each attempt that failed: only by then systemd may have given up.
    QObject::connect(&client, &service::DaemonClient::closed, &serviceSwitch, [this](bool planned) {
        if (!planned)
            serviceSwitch.check();
    });
    QObject::connect(&service, &Service::connected, &connection, [this](bool isFirst) {
        qCInfo(log) << "Connected to the service";
        if (isFirst)
            connectAtStart();
    });
    serviceSwitch.check();
    client.open();
}

ClaimWindow Session::claimWindow() const {
    return [this](const WindowNamed &named) { return parentWindow.claim(named); };
}

void Session::onWindowActive() {
    if (service.contact() != service::ServiceState::Contact::Connected)
        return;
    account.refresh();
    service.readVersionInfo();
}

// The time that is left may not be known yet. The service refuses if there is none.
void Session::connectAtStart() {
    if (!options.isDevelopment && preferences.values().autoConnect &&
        account.access() == home::Access::Ready)
        connection.connectTunnel();
}

} // namespace krtek::app
