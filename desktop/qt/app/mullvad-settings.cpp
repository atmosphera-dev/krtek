// SPDX-License-Identifier: GPL-3.0-or-later
#include "mullvad-settings.h"

#include "settings/settings-texts.h"

#include <QLoggingCategory>
#include <QPromise>

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.settings")

} // namespace

MullvadSettings::MullvadSettings(service::DaemonClient &client, QObject *parent)
    : QObject(parent), m_client(client) {}

MullvadSettings::Saved MullvadSettings::add(const char *what, const std::function<Answer()> &send) {
    // For the caller. What waits for `m_last` is the next change.
    const auto saved = std::make_shared<QPromise<bool>>();
    saved->start();
    m_last = m_last.then(this, send)
                 .unwrap()
                 .then(this, [what, saved](const Result<Done, service::CallError> &result) {
                     if (!result)
                         qCWarning(log).noquote()
                             << "Changing" << what << "failed:" << result.error().message;
                     saved->addResult(result.isOk());
                     saved->finish();
                 });
    return saved->future();
}

MullvadSettings::Saved
MullvadSettings::addChange(const char *what,
                           const std::function<Answer(const settings::Settings &)> &send) {
    using Read = Result<settings::Settings, service::CallError>;
    return add(what, [this, send] {
        return m_client.getSettings()
            .then(this,
                  [send](const Read &newest) {
                      return newest ? send(newest.value())
                                    : QtFuture::makeReadyValueFuture(
                                          Result<Done, service::CallError>(newest.error()));
                  })
            .unwrap();
    });
}

MullvadSettings::Saved MullvadSettings::setEnableIpv6(bool on) {
    return add("IPv6 in the tunnel", [this, on] { return m_client.setEnableIpv6(on); });
}

MullvadSettings::Saved MullvadSettings::setQuantumResistant(bool on) {
    return add("quantum resistance", [this, on] { return m_client.setQuantumResistant(on); });
}

MullvadSettings::Saved MullvadSettings::setDaita(bool on) {
    return add("DAITA", [this, on] { return m_client.setDaita(on); });
}

MullvadSettings::Saved MullvadSettings::setMtu(uint mtu) {
    return add("the MTU", [this, mtu] { return m_client.setMtu(mtu); });
}

MullvadSettings::Saved MullvadSettings::setShowBetaReleases(bool on) {
    return add("the beta program", [this, on] { return m_client.setShowBetaReleases(on); });
}

MullvadSettings::Saved MullvadSettings::importOverrides(const QString &json) {
    return add("the server addresses", [this, json] { return m_client.applyJsonSettings(json); });
}

MullvadSettings::Saved MullvadSettings::clearOverrides() {
    return add("the server addresses", [this] { return m_client.clearRelayOverrides(); });
}

MullvadSettings::Saved MullvadSettings::changeDns(const settings::DnsChange &change) {
    return addChange("DNS", [this, change](const settings::Settings &newest) {
        return m_client.setDnsOptions(change(newest.tunnelOptions.dns));
    });
}

MullvadSettings::Saved MullvadSettings::changeObfuscation(
    const std::function<settings::Obfuscation(const settings::Obfuscation &)> &change) {
    return addChange("anti-censorship", [this, change](const settings::Settings &newest) {
        return m_client.setObfuscation(change(newest.obfuscation));
    });
}

MullvadSettings::Saved MullvadSettings::changeRelays(
    const std::function<settings::RelayChoice(const settings::RelayChoice &)> &change) {
    return addChange("the servers", [this, change](const settings::Settings &newest) {
        if (!settings::canChooseRelays(newest.relay))
            return QtFuture::makeReadyValueFuture(Result<Done, service::CallError>(
                service::CallError{.message = u"they can't be read"_s}));
        return m_client.setRelayChoice(change(settings::relayChoiceOf(newest.relay)));
    });
}

} // namespace krtek::app
