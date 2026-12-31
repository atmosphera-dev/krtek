// SPDX-License-Identifier: GPL-3.0-or-later
#include "mullvad-settings.h"

#include "locations/custom-lists.h"
#include "settings/access-methods.h"
#include "settings/settings-texts.h"

#include <QLoggingCategory>
#include <QPromise>

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.settings")

using Changed = Result<Done, service::CallError>;

QFuture<Changed> failed(const QString &why) {
    return QtFuture::makeReadyValueFuture(Changed(service::CallError{.message = why}));
}

bool isYes(const Result<bool, service::CallError> &answer) {
    return answer && answer.value();
}

// The kind of error goes to `problem`, for the page. The rest is for the log.
template <typename Value>
QFuture<Changed> withoutKind(QObject *context, QFuture<Result<Value, settings::NameError>> answer,
                             const std::shared_ptr<settings::NameError> &problem) {
    return answer.then(
        context, [problem](const Result<Value, settings::NameError> &result) -> Changed {
            if (result)
                return Done();
            *problem = result.error();
            return service::CallError{.message = *problem == settings::NameError::AlreadyExists
                                                     ? u"the name is used already"_s
                                                     : u"the service refused"_s};
        });
}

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

MullvadSettings::Saved MullvadSettings::setAccessMethodOn(const QString &id, bool on) {
    return addChange("a way to the API", [this, id, on](const settings::Settings &newest) {
        auto method = settings::findAccessMethod(newest.accessMethods, id);
        if (!method)
            return failed(u"it is gone"_s);
        method->enabled = on;
        return withoutKind(this, m_client.updateAccessMethod(*method),
                           std::make_shared<settings::NameError>());
    });
}

MullvadSettings::Saved MullvadSettings::removeAccessMethod(const QString &id) {
    return add("a way to the API", [this, id] { return m_client.removeAccessMethod(id); });
}

// Tests are not in the queue, because they take some time and change nothing.
QFuture<bool> MullvadSettings::testAccessMethod(const QString &id) {
    return m_client.testAccessMethod(id).then(this, isYes);
}

QFuture<bool> MullvadSettings::testProxy(const settings::Proxy &proxy) {
    return m_client.testProxy(proxy).then(this, isYes);
}

QFuture<bool> MullvadSettings::useAccessMethod(const QString &id) {
    return testAccessMethod(id).then(this, [this, id, use = ++m_uses](bool isReachable) {
        if (isReachable && use == m_uses)
            add("the way to the API", [this, id] { return m_client.useAccessMethod(id); });
        return isReachable;
    });
}

QFuture<std::optional<settings::NameError>>
MullvadSettings::saveAccessMethod(const settings::AccessMethod &method) {
    using Problem = std::optional<settings::NameError>;
    const auto problem = std::make_shared<settings::NameError>(settings::NameError::Failed);
    const auto send = [this, method, problem](const settings::Settings &newest) {
        if (method.id.isEmpty())
            return withoutKind(this, m_client.addAccessMethod(method), problem);
        const auto stored = settings::findAccessMethod(newest.accessMethods, method.id);
        if (!stored)
            return failed(u"it is gone"_s);
        auto changed = method;
        changed.enabled = stored->enabled;
        return withoutKind(this, m_client.updateAccessMethod(changed), problem);
    };
    return addChange("a way to the API", send).then(this, [problem](bool worked) {
        return worked ? Problem() : Problem(*problem);
    });
}

QFuture<MullvadSettings::NameProblem> MullvadSettings::createList(const relays::CustomList &list) {
    const auto problem = std::make_shared<settings::NameError>(settings::NameError::Failed);
    return add("a list of places",
               [this, list, problem] {
                   return withoutKind(this, m_client.createCustomList(list), problem);
               })
        .then(this,
              [problem](bool worked) { return worked ? NameProblem() : NameProblem(*problem); });
}

QFuture<MullvadSettings::NameProblem> MullvadSettings::changeList(
    const QString &id,
    const std::function<relays::CustomList(const relays::CustomList &)> &change) {
    const auto problem = std::make_shared<settings::NameError>(settings::NameError::Failed);
    const auto send = [this, id, change, problem](const settings::Settings &newest) {
        const auto *list = locations::findList(newest.customLists, id);
        if (!list)
            return failed(u"it is gone"_s);
        return withoutKind(this, m_client.updateCustomList(change(*list)), problem);
    };
    return addChange("a list of places", send).then(this, [problem](bool worked) {
        return worked ? NameProblem() : NameProblem(*problem);
    });
}

MullvadSettings::Saved MullvadSettings::deleteList(const QString &id) {
    return add("a list of places", [this, id] { return m_client.deleteCustomList(id); });
}

MullvadSettings::Saved MullvadSettings::setEnableRecents(bool on) {
    return add("the recent places", [this, on] { return m_client.setEnableRecents(on); });
}

MullvadSettings::Saved MullvadSettings::changeDns(const settings::DnsChange &change) {
    return addChange("DNS", [this, change](const settings::Settings &newest) {
        const auto &before = newest.tunnelOptions.dns;
        const auto after = change.make(before);
        return m_client.setDnsOptions(after).then(this,
                                                  [change, before, after](const Changed &result) {
                                                      if (result && change.accepted)
                                                          change.accepted(before, after);
                                                      return result;
                                                  });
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
            return failed(u"they can't be read"_s);
        return m_client.setRelayChoice(change(settings::relayChoiceOf(newest.relay)));
    });
}

} // namespace krtek::app
