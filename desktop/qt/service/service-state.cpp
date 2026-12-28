// SPDX-License-Identifier: GPL-3.0-or-later
#include "service-state.h"

#include "account-conversions.h"

#include <QLoggingCategory>

using namespace Qt::StringLiterals;

namespace krtek::service {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.service")

networks::Supported &supportOf(networks::Support &support, NetworkFeature feature) {
    switch (feature) {
    case NetworkFeature::ImportTunnel:
        return support.importTunnel;
    case NetworkFeature::DeleteTunnel:
        return support.deleteTunnel;
    case NetworkFeature::Ping:
        return support.ping;
    case NetworkFeature::DnsCheck:
        return support.dnsCheck;
    }
    Q_UNREACHABLE_RETURN(support.importTunnel);
}

} // namespace

ServiceState::ServiceState(DaemonClient &client, bool wantsVersionInfo, QObject *parent)
    : QObject(parent), m_client(client), m_wantsVersionInfo(wantsVersionInfo) {
    connect(&client, &DaemonClient::opened, this, &ServiceState::onOpened);
    connect(&client, &DaemonClient::closed, this, &ServiceState::onClosed);
    connect(&client, &DaemonClient::received, this, &ServiceState::take);
    connect(&client, &DaemonClient::supportSeen, this, [this](NetworkFeature feature, bool isYes) {
        setSupport(feature, isYes ? networks::Supported::Yes : networks::Supported::No);
    });
}

// Asks for one value and takes it. Without it, the connection is of no use.
template <typename Value, typename Take>
ServiceState::Step ServiceState::step(const QString &name,
                                      DaemonClient::Answer<Value> (DaemonClient::*ask)(),
                                      Take take) {
    return {name, [this, name, ask, take](const Next &next) {
                (m_client.*ask)().then(
                    this, [this, name, take, next](const Result<Value, CallError> &result) {
                        if (!result)
                            return m_client.giveUp(
                                u"Reading %1 failed: %2"_s.arg(name, result.error().message));
                        take(result.value());
                        next();
                    });
            }};
}

// The events are listened to already, so no change is missed in between.
QList<ServiceState::Step> ServiceState::startSteps() {
    QList<Step> steps;
    if (!m_hasAskedForPostUpgrade)
        steps << step(u"the state of the upgrade"_s, &DaemonClient::isPerformingPostUpgrade,
                      [this](bool isPerforming) {
                          m_hasAskedForPostUpgrade = true;
                          setPerformingPostUpgrade(isPerforming);
                      });
    steps << step(u"the account history"_s, &DaemonClient::getAccountHistory,
                  [this](const QString &number) { setAccountHistory(number); });
    // An error counts as no.
    steps << Step{u"split tunneling"_s, [this](const Next &next) {
                      m_client.isSplitTunnelSupported().then(
                          this, [this, next](const Result<bool, CallError> &result) {
                              if (!m_client.isConnected())
                                  return;
                              m_isSplitTunnelSupported = result && result.value();
                              next();
                          });
                  }};
    steps << step(u"the tunnel state"_s, &DaemonClient::getTunnelState,
                  [this](const tunnel::State &state) { takeEvent(state); });
    steps << step(u"the device"_s, &DaemonClient::getDevice,
                  [this](const account::DeviceState &device) {
                      takeEvent(deviceEventFor(device));
                      if (device.login == account::Login::LoggedIn)
                          m_client.updateDevice();
                  });
    steps << step(u"the settings"_s, &DaemonClient::getSettings,
                  [this](const settings::Settings &settings) { takeEvent(settings); });
    steps << step(u"the API access method"_s, &DaemonClient::getCurrentAccessMethod,
                  [this](const settings::AccessMethod &method) { takeEvent(method); });
    steps << step(u"the servers"_s, &DaemonClient::getRelayList,
                  [this](const relays::RelayList &list) { takeEvent(list); });
    steps << step(u"the changes of old settings"_s, &DaemonClient::getMigrations,
                  [this](const QList<settings::Migration> &all) { m_migrations = all; });
    steps << step(u"the version"_s, &DaemonClient::getCurrentVersion,
                  [this](const QString &version) { m_serviceVersion = version; });
    steps << step(u"the ciphers"_s, &DaemonClient::getShadowsocksCiphers,
                  [this](const QStringList &ciphers) { m_shadowsocksCiphers = ciphers; });
    return steps;
}

void ServiceState::run(QList<Step> steps) {
    if (steps.isEmpty())
        return onStarted();
    const Step first = steps.takeFirst();
    first.run([this, steps] {
        // The first answer shows that the service is there.
        setContact(Contact::Connecting);
        run(steps);
    });
}

void ServiceState::onOpened() {
    readNetworks();
    run(startSteps());
}

void ServiceState::onStarted() {
    readVersionInfo();
    const bool isFirst = !std::exchange(m_wasConnected, true);
    m_lossWasPlanned = false;
    setContact(Contact::Connected);
    emit connected(isFirst);
}

void ServiceState::onClosed(bool planned) {
    resetNetworks();
    const bool isNewLoss = m_contact == Contact::Connected;
    const bool failedToReturn = m_contact == Contact::Lost && m_lossWasPlanned && !planned;
    if (isNewLoss || !planned)
        m_lossWasPlanned = m_wasConnected && planned;
    setContact(m_wasConnected ? Contact::Lost : Contact::Never);
    if (failedToReturn)
        emit contactChanged(); // the contact is the same, but the loss is a real one now
    if (isNewLoss || failedToReturn)
        emit contactLost(planned);
}

void ServiceState::setContact(Contact contact) {
    if (m_contact == contact)
        return;
    m_contact = contact;
    emit contactChanged();
}

void ServiceState::take(const DaemonEvent &event) {
    std::visit([this](const auto &value) { takeEvent(value); }, event);
}

void ServiceState::takeEvent(const tunnel::State &state) {
    m_tunnelState = state;
    emit tunnelStateChanged();
}

void ServiceState::takeEvent(const settings::Settings &settings) {
    const auto before = std::exchange(m_settings, settings);
    emit settingsChanged(before);
}

void ServiceState::takeEvent(const relays::RelayList &list) {
    m_relayList = list;
    emit relayListChanged();
}

void ServiceState::takeEvent(const versions::VersionInfo &info) {
    if (!m_wantsVersionInfo)
        return;
    m_versionInfo = info;
    emit versionInfoChanged();
}

void ServiceState::takeEvent(const account::DeviceEvent &event) {
    m_device = event.state;
    readAccountHistory();
    if (m_isPerformingPostUpgrade)
        readPostUpgrade();
    emit deviceChanged(event);
}

void ServiceState::takeEvent(const QList<account::Device> &devices) {
    emit devicesChanged(devices);
}

void ServiceState::takeEvent(const settings::AccessMethod &method) {
    m_currentAccessMethod = method;
    emit currentAccessMethodChanged();
}

// Only a newer one counts.
void ServiceState::takeEvent(const networks::TunnelStatus &status) {
    if (m_networks.tunnel && status.revision <= m_networks.tunnel->revision)
        return;
    m_networks.tunnel = status;
    emit networksChanged();
}

// The service repeats a revision when only details have changed.
void ServiceState::takeEvent(const networks::LocalStatus &status) {
    if (m_networks.local && status.revision < m_networks.local->revision)
        return;
    m_networks.local = status;
    emit networksChanged();
}

void ServiceState::readVersionInfo() {
    if (!m_wantsVersionInfo)
        return;
    m_client.getVersionInfo().then(
        this, [this](const Result<versions::VersionInfo, CallError> &result) {
            if (result)
                takeEvent(result.value());
            else
                qCWarning(log).noquote() << "No version info:" << result.error().message;
        });
}

void ServiceState::readAccountHistory() {
    m_client.getAccountHistory().then(this, [this](const Result<QString, CallError> &result) {
        if (result)
            setAccountHistory(result.value());
    });
}

void ServiceState::setAccountHistory(const QString &number) {
    if (m_accountHistory == number)
        return;
    m_accountHistory = number;
    emit accountHistoryChanged();
}

void ServiceState::readPostUpgrade() {
    m_client.isPerformingPostUpgrade().then(this, [this](const Result<bool, CallError> &result) {
        if (result)
            setPerformingPostUpgrade(result.value());
    });
}

void ServiceState::setPerformingPostUpgrade(bool isPerforming) {
    if (m_isPerformingPostUpgrade == isPerforming)
        return;
    m_isPerformingPostUpgrade = isPerforming;
    emit isPerformingPostUpgradeChanged();
}

// None of this may hold up the rest. A status that can't be read is not worth a message: what the
// service says about these calls must not get into the log.
void ServiceState::readNetworks() {
    m_client.getTunnelStatus().then(
        this, [this](const Result<networks::TunnelStatus, CallError> &result) {
            if (result)
                takeEvent(result.value());
        });
    m_client.getLocalStatus().then(
        this, [this](const Result<networks::LocalStatus, CallError> &result) {
            if (m_client.isConnected())
                takeEvent(result ? result.value() : networks::LocalStatus());
        });
    using enum NetworkFeature;
    for (const auto feature : {ImportTunnel, DeleteTunnel, Ping, DnsCheck})
        probe(feature);
}

// What a real call has shown meanwhile is worth more.
void ServiceState::probe(NetworkFeature feature) {
    m_client.probeSupport(feature).then(this, [this, feature](networks::Supported supported) {
        if (supportOf(m_networks.support, feature) == networks::Supported::Unknown)
            setSupport(feature, supported);
    });
}

void ServiceState::setSupport(NetworkFeature feature, networks::Supported supported) {
    auto &current = supportOf(m_networks.support, feature);
    if (current == supported)
        return;
    current = supported;
    emit networksChanged();
}

void ServiceState::resetNetworks() {
    if (m_networks == Networks())
        return;
    m_networks = {};
    emit networksChanged();
}

} // namespace krtek::service
