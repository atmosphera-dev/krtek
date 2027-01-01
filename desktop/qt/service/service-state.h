// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "daemon-client.h"
#include "growing-pause.h"

#include <array>
#include <functional>

namespace krtek::service {

// What the service last said, and whether it is there.
//
// After each connect it reads everything in a fixed order. Only then the contact is Connected, so
// nobody sees half a state. If a step fails, the connection is dropped and made again later.
//
// After a loss the values stay, as the last ones known, and contact() tells that they are old. Those
// about the private networks start from nothing, because a service that has restarted counts its
// revisions from the beginning.
class ServiceState : public QObject {
    Q_OBJECT
    Q_PROPERTY(Contact contact READ contact NOTIFY contactChanged)
    Q_PROPERTY(bool lossWasPlanned READ lossWasPlanned NOTIFY contactChanged)

public:
    // Never: not once since the app started. Connecting: it answers, and is being read.
    enum class Contact { Never, Connecting, Connected, Lost };
    Q_ENUM(Contact)

    struct Networks {
        std::optional<networks::TunnelStatus> tunnel{};
        std::optional<networks::LocalStatus> local{};
        networks::Support support{};

        bool operator==(const Networks &) const = default;
    };

    // Without `wantsVersionInfo`, nothing about newer versions is asked or taken.
    explicit ServiceState(DaemonClient &client, bool wantsVersionInfo = true,
                          QObject *parent = nullptr);

    Contact contact() const { return m_contact; }
    // With Lost: the app itself closed the connection, because the computer went to sleep. Not any
    // more once an attempt to come back has failed.
    bool lossWasPlanned() const { return m_lossWasPlanned; }

    // Valid from the first Connected on.
    const tunnel::State &tunnelState() const { return m_tunnelState; }
    const account::DeviceState &device() const { return m_device; }
    const QString &accountHistory() const { return m_accountHistory; }
    const settings::Settings &settings() const { return m_settings; }
    const relays::RelayList &relayList() const { return m_relayList; }
    const settings::AccessMethod &currentAccessMethod() const { return m_currentAccessMethod; }
    const QStringList &shadowsocksCiphers() const { return m_shadowsocksCiphers; }
    const QList<settings::Migration> &migrations() const { return m_migrations; }
    const QString &serviceVersion() const { return m_serviceVersion; }
    const versions::VersionInfo &versionInfo() const { return m_versionInfo; }
    bool isSplitTunnelSupported() const { return m_isSplitTunnelSupported; }
    bool isPerformingPostUpgrade() const { return m_isPerformingPostUpgrade; }
    const Networks &networks() const { return m_networks; }
    // Between the questions for a status in there, while there is no answer.
    static GrowingPause pauseForStatus();

    // Also asked for by the app itself, for example when its window gets the focus.
    void readVersionInfo();
    void readAccountHistory();

signals:
    void contactChanged();
    // Everything has been read. `isFirst`: for the first time since the app started.
    void connected(bool isFirst);
    // The service went away while it was connected, or did not come back after the computer slept.
    void contactLost(bool planned);

    void tunnelStateChanged();
    void deviceChanged(const krtek::account::DeviceEvent &event);
    void devicesChanged(const krtek::account::DeviceList &list);
    void accountHistoryChanged();
    void settingsChanged(const krtek::settings::Settings &before);
    void relayListChanged();
    void currentAccessMethodChanged();
    void shadowsocksCiphersChanged();
    void versionInfoChanged();
    void isPerformingPostUpgradeChanged();
    void networksChanged();

private:
    using Next = std::function<void()>;
    struct Step {
        QString name;
        std::function<void(const Next &)> run;
    };

    template <typename Value, typename Take>
    Step step(const QString &name, DaemonClient::Answer<Value> (DaemonClient::*ask)(), Take take);
    template <typename Event, typename Value, typename Take>
    Step stepUnlessTold(const QString &name, DaemonClient::Answer<Value> (DaemonClient::*ask)(),
                        Take take);
    template <typename Event> quint64 &eventsOf();
    QList<Step> startSteps();
    void run(QList<Step> steps);

    void onOpened();
    void onClosed(bool planned);
    void onStarted();
    void setContact(Contact contact);

    void take(const DaemonEvent &event);
    void takeEvent(const tunnel::State &state);
    void takeEvent(const settings::Settings &settings);
    void takeEvent(const relays::RelayList &list);
    void takeEvent(const versions::VersionInfo &info);
    void takeEvent(const account::DeviceEvent &event);
    void takeEvent(const account::DeviceList &list);
    void takeEvent(const settings::AccessMethod &method);
    void takeEvent(const networks::TunnelStatus &status);
    void takeEvent(const networks::LocalStatus &status);

    void readNetworks();
    template <typename Status>
    void askForStatus(DaemonClient::Answer<Status> (DaemonClient::*ask)(),
                      std::optional<Status> Networks::*place, GrowingPause pause);
    void probe(NetworkFeature feature);
    void setSupport(NetworkFeature feature, networks::Supported supported);
    void resetNetworks();
    void setAccountHistory(const QString &number);
    void readPostUpgrade();
    void setPerformingPostUpgrade(bool isPerforming);

    DaemonClient &m_client;
    const bool m_wantsVersionInfo;
    Contact m_contact = Contact::Never;
    bool m_lossWasPlanned = false;
    bool m_wasConnected = false;
    bool m_hasAskedForPostUpgrade = false;
    // How many events of each kind have come.
    std::array<quint64, std::variant_size_v<DaemonEvent>> m_events{};

    tunnel::State m_tunnelState;
    account::DeviceState m_device;
    QString m_accountHistory;
    settings::Settings m_settings;
    relays::RelayList m_relayList;
    settings::AccessMethod m_currentAccessMethod;
    QStringList m_shadowsocksCiphers;
    QList<settings::Migration> m_migrations;
    QString m_serviceVersion;
    versions::VersionInfo m_versionInfo;
    bool m_isSplitTunnelSupported = false;
    bool m_isPerformingPostUpgrade = false;
    Networks m_networks;
};

} // namespace krtek::service
