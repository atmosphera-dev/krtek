// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "service-state.h"
#include "settings/dns-options.h"

namespace krtek::app {

// Changes the settings of Mullvad, one after the other. The service takes the DNS options, the choice of
// servers and the ways around censorship only as a whole. So each change is made on what the service has
// after the change before it, and none undoes another one.
class MullvadSettings : public QObject {
    Q_OBJECT

public:
    // Whether it worked. The problem is in the log.
    using Saved = QFuture<bool>;

    explicit MullvadSettings(service::DaemonClient &client, QObject *parent = nullptr);

    Saved setEnableIpv6(bool on);
    Saved setQuantumResistant(bool on);
    Saved setDaita(bool on);
    Saved setMtu(uint mtu); // 0: the default
    Saved setShowBetaReleases(bool on);
    // Other addresses for the servers, as JSON.
    Saved importOverrides(const QString &json);
    Saved clearOverrides();

    // Ways to reach Mullvad's API.
    Saved setAccessMethodOn(const QString &id, bool on);
    Saved removeAccessMethod(const QString &id);
    // Whether the API can be reached with it.
    QFuture<bool> testAccessMethod(const QString &id);
    QFuture<bool> testProxy(const settings::Proxy &proxy);
    // Tests it first, and gives whether it can be reached. Only then it is used, also when nobody waits for
    // the result any more. If the user chooses another one meanwhile, that one counts.
    QFuture<bool> useAccessMethod(const QString &id);
    // Adds it if it has no id. Otherwise it stays on or off as it is. Gives what was wrong, if anything.
    QFuture<std::optional<settings::NameError>>
    saveAccessMethod(const settings::AccessMethod &method);

    // Lists of places. They give what was wrong, if anything.
    using NameProblem = std::optional<settings::NameError>;
    QFuture<NameProblem> createList(const relays::CustomList &list);
    QFuture<NameProblem>
    changeList(const QString &id,
               const std::function<relays::CustomList(const relays::CustomList &)> &change);
    Saved deleteList(const QString &id);
    Saved setEnableRecents(bool on);

    Saved changeDns(const settings::DnsChange &change);
    Saved changeObfuscation(
        const std::function<settings::Obfuscation(const settings::Obfuscation &)> &change);
    // Does nothing if the app can't read which servers are chosen.
    Saved
    changeRelays(const std::function<settings::RelayChoice(const settings::RelayChoice &)> &change);

private:
    using Answer = service::DaemonClient::Answer<Done>;
    Saved add(const char *what, const std::function<Answer()> &send);
    Saved addChange(const char *what,
                    const std::function<Answer(const settings::Settings &)> &send);

    service::DaemonClient &m_client;
    QFuture<void> m_last = QtFuture::makeReadyVoidFuture();
    // How often the user has chosen a way to the API. Only the last choice counts.
    int m_uses = 0;
};

} // namespace krtek::app
