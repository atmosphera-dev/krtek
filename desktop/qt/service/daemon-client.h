// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account-state.h"
#include "call-error.h"
#include "private-networks/types.h"
#include "relay-list.h"
#include "relay-query.h"
#include "result.h"
#include "settings-state.h"
#include "tunnel-state.h"
#include "version-info.h"

#include <QFuture>
#include <QObject>
#include <QTimer>

#include <chrono>
#include <memory>

namespace krtek::service {

struct ClientOptions {
    QString socket = QStringLiteral("/var/run/krtek");
    // Who has to own the socket. Nobody in particular with --ignore-socket-uid-check.
    std::optional<uint> owner = 0;
    std::chrono::milliseconds retryAfter = std::chrono::seconds(3);
    // How long a new connection may stay silent before another one is tried.
    std::chrono::milliseconds answerWithin = std::chrono::seconds(10);
    // A service that has been silent for so long hangs. One that is only busy waits up to 10 s for an
    // answer of the kernel that got lost, and has been silent for 16 s on a computer with too much to do.
    std::chrono::milliseconds hangsAfter = std::chrono::seconds(30);
    // The pause before an open connection is asked again whether the service still answers.
    std::chrono::milliseconds askEvery = std::chrono::seconds(10);
};

// What the service reports on its own.
using DaemonEvent =
    std::variant<tunnel::State, settings::Settings, relays::RelayList, versions::VersionInfo,
                 account::DeviceEvent, account::DeviceList, settings::AccessMethod,
                 networks::TunnelStatus, networks::LocalStatus>;

enum class NetworkFeature { ImportTunnel, DeleteTunnel, Ping, DnsCheck };

// The connection to Krtek's service, and all its calls that the app uses.
//
// While it is open, it connects again and again, for ever. Each call gives a future that always gets
// a result, unless the client is deleted before: without a connection at once, and when the connection
// is lost while the call is open. Nothing of a lost connection arrives later.
//
// Calls about the private networks give only the words of their error types, never a message.
class DaemonClient : public QObject {
    Q_OBJECT

public:
    template <typename Value, typename Error = CallError>
    using Answer = QFuture<Result<Value, Error>>;

    explicit DaemonClient(ClientOptions options = {}, QObject *parent = nullptr);
    ~DaemonClient() override;

    // Starts to connect. Also after close(), for example when the computer wakes up.
    void open();
    // On purpose, for example because the computer goes to sleep.
    void close();
    // Drops a connection that is of no use, and tries again later.
    void giveUp(const QString &reason);

    bool isConnected() const;
    // The service is there, but hangs. See `silentChanged()`.
    bool isSilent() const { return m_silentFor >= m_options.hangsAfter; }
    // Goes up with each connection. Tells whether an answer belongs to the present one.
    quint64 era() const { return m_era; }

    // Tunnel
    Answer<Done> connectTunnel();
    Answer<Done> disconnectTunnel(tunnel::DisconnectSource source);
    Answer<Done> reconnectTunnel();
    Answer<tunnel::State> getTunnelState();

    // Account and devices
    Answer<QString> createAccount();
    Answer<Done, account::LoginError> login(const QString &accountNumber);
    Answer<Done> logout(account::LogoutSource source);
    Answer<QDateTime, account::AccountDataError> getExpiry(const QString &accountNumber);
    Answer<QString> getAccountHistory(); // the last number, or empty
    Answer<Done> clearAccountHistory();
    Answer<QString> getWwwAuthToken();
    Answer<account::Voucher, account::VoucherError> submitVoucher(const QString &code);
    Answer<Done, account::DeletionError> deleteAccount(const QString &confirmedNumber);
    Answer<account::DeviceState> getDevice();
    Answer<Done> updateDevice();
    Answer<QList<account::Device>> listDevices(const QString &accountNumber);
    Answer<Done> removeDevice(const QString &accountNumber, const QString &deviceId);

    // Settings
    Answer<settings::Settings> getSettings();
    Answer<Done> setAllowLan(bool on);
    Answer<Done> setShowBetaReleases(bool on);
    Answer<Done> setLockdownMode(bool on);
    Answer<Done> setAutoConnect(bool on);
    Answer<Done> setEnableIpv6(bool on);
    Answer<Done> setDaita(bool on);
    Answer<Done> setEnableRecents(bool on);
    Answer<Done> setQuantumResistant(bool on);
    Answer<Done> setMtu(uint mtu); // 0: the default
    Answer<Done> setDnsOptions(const settings::DnsOptions &options);
    Answer<Done> setRelayChoice(const settings::RelayChoice &choice);
    Answer<Done> setObfuscation(const settings::Obfuscation &obfuscation);
    Answer<Done> applyJsonSettings(const QString &json);
    Answer<Done> clearRelayOverrides();
    Answer<QList<settings::Migration>> getMigrations();
    Answer<Done> clearMigrations();

    // Servers and lists of them
    Answer<relays::RelayList> getRelayList();
    Answer<relays::Partitions> partitionRelays(const relays::Query &query);
    Answer<Done, settings::NameError> createCustomList(const relays::CustomList &list);
    Answer<Done, settings::NameError> updateCustomList(const relays::CustomList &list);
    Answer<Done> deleteCustomList(const QString &id);

    // Ways to reach Mullvad's API
    Answer<QString, settings::NameError> addAccessMethod(const settings::AccessMethod &method);
    Answer<Done, settings::NameError> updateAccessMethod(const settings::AccessMethod &method);
    Answer<Done> removeAccessMethod(const QString &id);
    Answer<Done> useAccessMethod(const QString &id);
    Answer<settings::AccessMethod> getCurrentAccessMethod();
    Answer<bool> testAccessMethod(const QString &id);
    Answer<bool> testProxy(const settings::Proxy &proxy);
    Answer<QStringList> getShadowsocksCiphers();

    // Apps outside of the tunnel. Linux only has the first one.
    Answer<bool> isSplitTunnelSupported();
    Answer<Done> addSplitTunnelApp(const QString &path);
    Answer<Done> removeSplitTunnelApp(const QString &path);
    Answer<Done> setSplitTunnel(bool on);
    Answer<bool> needsFullDiskPermissions();
    Answer<Done> checkVolumes();

    // Versions and upgrades
    Answer<QString> getCurrentVersion();
    Answer<versions::VersionInfo> getVersionInfo();
    Answer<bool> isPerformingPostUpgrade();
    Answer<Done> prepareRestart(bool quit);
    Answer<Done> startUpgrade();
    Answer<Done> abortUpgrade();
    Answer<QString> getUpgradeCacheFolder();

    // Private networks
    Answer<networks::TunnelStatus> getTunnelStatus();
    Answer<networks::LocalStatus> getLocalStatus();
    // Compares and sets: a conflict if the stored settings are not those of policy.snapshot.
    Answer<Done, networks::PolicyError> setPolicy(const networks::Policy &policy);
    Answer<Done, networks::DeleteTunnelError> deleteTunnel(quint64 snapshot);
    Answer<networks::ImportPreview, networks::ImportError> previewImport(const QByteArray &utf8);
    Answer<networks::ImportPreview, networks::ImportError>
    previewManualImport(const networks::ManualTunnel &tunnel);
    Answer<Done, networks::ImportError>
    confirmImport(const networks::ImportConfirmation &confirmation);
    Answer<Done, networks::ImportError> cancelImport(const QString &draftId);
    Answer<networks::Route, networks::ToolError> inspectPingRoute(const QString &address);
    Answer<QList<networks::DnsAnswer>, networks::ToolError> runDnsCheck(const QString &domain);
    // Asks with an empty request, which a service that knows the call refuses before it does anything.
    QFuture<networks::Supported> probeSupport(NetworkFeature feature);

signals:
    // The service may not be there yet: only its first answer shows that it is.
    void opened();
    // Also after each attempt that failed. `planned` only after close().
    void closed(bool planned);
    // What isSilent() says. It answers again a while before all is read that the first page needs.
    void silentChanged();
    void received(const krtek::service::DaemonEvent &event);
    void upgradeProgressed(const krtek::versions::UpgradeEvent &event);
    // A real call showed whether the service knows it.
    void supportSeen(krtek::service::NetworkFeature feature, bool supported);

private:
    class Calls;
    template <typename Value, typename Error>
    Answer<Value, Error> learn(NetworkFeature feature, Answer<Value, Error> answer);
    void connectNow();
    void fail(const QString &reason);
    void drop(bool planned);
    void onHeard();
    void onSilence();
    void askWhetherItAnswers();
    void onAnswer();
    void setSilentFor(std::chrono::milliseconds time);

    const ClientOptions m_options;
    const std::unique_ptr<Calls> m_calls;
    quint64 m_era = 0;
    QTimer m_retry;
    QTimer m_silence;
    QTimer m_nextQuestion;
    bool m_isAsking = false;
    // Since its last answer to that question, on all connections together.
    std::chrono::milliseconds m_silentFor{0};
    QString m_lastProblem; // so that the log has each only once
};

} // namespace krtek::service
