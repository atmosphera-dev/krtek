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

template <typename Event> quint64 &ServiceState::eventsOf() {
    return m_events[DaemonEvent(std::in_place_type<Event>).index()];
}

// An answer and an event travel in streams of their own, so an answer can come after an event that is
// newer. Every change sends an event, so whatever came since the question is at least as new.
template <typename Event, typename Value, typename Take>
ServiceState::Step ServiceState::stepUnlessTold(const QString &name,
                                                DaemonClient::Answer<Value> (DaemonClient::*ask)(),
                                                Take take) {
    const auto before = std::make_shared<quint64>(0);
    const Step asking = step(name, ask, [this, before, take](const Value &value) {
        if (eventsOf<Event>() == *before)
            take(value);
    });
    return {name, [this, before, asking](const Next &next) {
                *before = eventsOf<Event>();
                asking.run(next);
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
    const auto take = [this](const auto &value) { takeEvent(value); };
    steps << stepUnlessTold<tunnel::State>(u"the tunnel state"_s, &DaemonClient::getTunnelState,
                                           take);
    steps << stepUnlessTold<account::DeviceEvent>(
        u"the device"_s, &DaemonClient::getDevice,
        [this](const account::DeviceState &device) { takeEvent(deviceEventFor(device)); });
    steps << Step{u"what the server knows about the device"_s, [this](const Next &next) {
                      if (m_device.login == account::Login::LoggedIn)
                          m_client.updateDevice();
                      next();
                  }};
    steps << stepUnlessTold<settings::Settings>(u"the settings"_s, &DaemonClient::getSettings,
                                                take);
    steps << stepUnlessTold<settings::AccessMethod>(u"the API access method"_s,
                                                    &DaemonClient::getCurrentAccessMethod, take);
    steps << stepUnlessTold<relays::RelayList>(u"the servers"_s, &DaemonClient::getRelayList, take);
    steps << step(u"the changes of old settings"_s, &DaemonClient::getMigrations,
                  [this](const QList<settings::Migration> &all) { m_migrations = all; });
    steps << step(u"the version"_s, &DaemonClient::getCurrentVersion,
                  [this](const QString &version) { m_serviceVersion = version; });
    steps << step(u"the ciphers"_s, &DaemonClient::getShadowsocksCiphers,
                  [this](const QStringList &ciphers) {
                      if (std::exchange(m_shadowsocksCiphers, ciphers) != ciphers)
                          emit shadowsocksCiphersChanged();
                  });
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
    // Also when the service has begun to answer again.
    const bool failedToReturn = m_lossWasPlanned && !planned;
    if (isNewLoss || !planned)
        m_lossWasPlanned = m_wasConnected && planned;
    const bool wasLost = m_contact == Contact::Lost;
    setContact(m_wasConnected ? Contact::Lost : Contact::Never);
    if (failedToReturn && wasLost)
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
    ++m_events[event.index()];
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

void ServiceState::takeEvent(const account::DeviceList &list) {
    emit devicesChanged(list);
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

// Until there is an answer, or an event has brought the status meanwhile. The service may only be busy for a
// moment, so the first pauses are short. What it says about these calls must not get into the log.
template <typename Status>
void ServiceState::askForStatus(DaemonClient::Answer<Status> (DaemonClient::*ask)(),
                                std::optional<Status> Networks::*place, GrowingPause pause) {
    const quint64 before = eventsOf<Status>();
    (m_client.*ask)().then(this, [=, this](const Result<Status, CallError> &result) mutable {
        // See stepUnlessTold(). The revision doesn't tell, because the service repeats it.
        if (result && eventsOf<Status>() == before)
            return takeEvent(result.value());
        const auto isMissing = [this, place, era = m_client.era()] {
            return m_client.isConnected() && m_client.era() == era && !(m_networks.*place);
        };
        if (!isMissing())
            return;
        const auto wait = pause.next();
        QTimer::singleShot(wait, this, [=, this] {
            if (isMissing())
                askForStatus(ask, place, pause);
        });
    });
}

GrowingPause ServiceState::pauseForStatus() {
    return {std::chrono::milliseconds(500), std::chrono::seconds(30)};
}

// None of this may hold up the rest.
void ServiceState::readNetworks() {
    askForStatus(&DaemonClient::getTunnelStatus, &Networks::tunnel, pauseForStatus());
    askForStatus(&DaemonClient::getLocalStatus, &Networks::local, pauseForStatus());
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
