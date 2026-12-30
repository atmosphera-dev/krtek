// SPDX-License-Identifier: GPL-3.0-or-later
#include "daemon-client.h"

#include "account-conversions.h"
#include "channel.h"
#include "daemon-client-calls.h"
#include "network-conversions.h"
#include "relay-conversions.h"
#include "settings-conversions.h"
#include "tunnel-conversions.h"
#include "version-conversions.h"

#include <QFileInfo>
#include <QLoggingCategory>

using namespace Qt::StringLiterals;

namespace krtek::service {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.service")

template <typename Value> std::optional<DaemonEvent> toEvent(const std::optional<Value> &value) {
    return value ? std::optional<DaemonEvent>(*value) : std::nullopt;
}

// Nothing for an event that this version doesn't know or can't use.
std::optional<DaemonEvent> readEvent(const rpc::DaemonEvent &event, PolicyStore &policies) {
    if (event.hasTunnelState())
        return toEvent(readTunnelState(event.tunnelState()));
    if (event.hasSettings())
        return toEvent(readSettings(event.settings(), policies.remember(event.settings())));
    if (event.hasRelayList())
        return readRelayList(event.relayList());
    if (event.hasVersionInfo())
        return readVersionInfo(event.versionInfo());
    if (event.hasDevice())
        return toEvent(readDeviceEvent(event.device()));
    if (event.hasRemoveDevice())
        return toEvent(readDeviceList(event.removeDevice()));
    if (event.hasNewAccessMethod())
        return toEvent(readAccessMethod(event.newAccessMethod()));
    if (event.hasHomeTunnelStatus())
        return toEvent(readTunnelStatus(event.homeTunnelStatus()));
    if (event.hasLocalNetworkStatus())
        return readLocalStatus(event.localNetworkStatus());
    return {};
}

} // namespace

google::protobuf::StringValue toString(const QString &value) {
    google::protobuf::StringValue message;
    message.setValue(value);
    return message;
}

google::protobuf::BoolValue toBool(bool value) {
    google::protobuf::BoolValue message;
    message.setValue(value);
    return message;
}

rpc::UUID toUuid(const QString &id) {
    rpc::UUID message;
    message.setValue(id);
    return message;
}

CallError DaemonClient::Calls::unreadable() {
    return {.code = StatusCode::Internal, .message = u"The answer can't be read"_s};
}

DaemonClient::Answer<QString> DaemonClient::Calls::askText(Method<Management, Empty> method) {
    using google::protobuf::StringValue;
    return askFor<StringValue>(
        method, Empty(), [](const StringValue &message) { return std::optional(message.value()); });
}

DaemonClient::Answer<bool> DaemonClient::Calls::askBool(Method<Management, Empty> method) {
    using google::protobuf::BoolValue;
    return askFor<BoolValue>(
        method, Empty(), [](const BoolValue &message) { return std::optional(message.value()); });
}

DaemonClient::DaemonClient(ClientOptions options, QObject *parent)
    : QObject(parent), m_options(std::move(options)), m_calls(std::make_unique<Calls>()) {
    registerMessages();
    m_retry.setSingleShot(true);
    m_retry.setInterval(m_options.retryAfter);
    connect(&m_retry, &QTimer::timeout, this, &DaemonClient::connectNow);
    m_silence.setSingleShot(true);
    m_silence.setInterval(m_options.answerWithin);
    connect(&m_silence, &QTimer::timeout, this, [this] {
        m_isSilent = true;
        giveUp(u"The service does not answer"_s);
    });
    m_nextQuestion.setSingleShot(true);
    m_nextQuestion.setInterval(m_options.askEvery);
    connect(&m_nextQuestion, &QTimer::timeout, this, &DaemonClient::askWhetherItAnswers);
}

DaemonClient::~DaemonClient() = default;

bool DaemonClient::isConnected() const {
    return m_calls->connection != nullptr;
}

void DaemonClient::open() {
    if (!m_calls->connection && !m_retry.isActive())
        connectNow();
}

void DaemonClient::close() {
    drop(true);
}

void DaemonClient::giveUp(const QString &reason) {
    // Whoever hears that a call has failed because of a loss may give up too. That is the same loss.
    if (isConnected())
        fail(reason);
}

void DaemonClient::fail(const QString &reason) {
    // Each try would write the same again otherwise.
    if (m_lastProblem != reason)
        qCWarning(log).noquote() << "No connection to the service:" << reason;
    m_lastProblem = reason;
    drop(false);
}

void DaemonClient::connectNow() {
    const QString socket = QFileInfo(m_options.socket).canonicalFilePath();
    if (const auto problem = socketProblem(socket, m_options.owner)) {
        m_isSilent = false;
        return fail(*problem);
    }

    ++m_era;
    auto *connection = new Connection(socket, this);
    m_calls->connection = connection;
    connect(connection, &Connection::heard, this, [this] {
        m_lastProblem.clear();
        if (!m_isAsking)
            onAnswer();
    });
    connect(connection, &Connection::ended, this, [this](const CallError &error) {
        m_isSilent = false;
        giveUp(error.message);
    });
    connect(connection, &Connection::upgradeEvent, this, [this](const rpc::AppUpgradeEvent &event) {
        emit upgradeProgressed(readUpgradeEvent(event));
    });
    connect(connection, &Connection::daemonEvent, this, [this](const rpc::DaemonEvent &event) {
        if (const auto converted = readEvent(event, m_calls->policies))
            emit received(*converted);
        else
            qCWarning(log) << "Skipped an event of kind" << int(event.eventField());
    });
    m_silence.start();
    connection->listen();
    if (m_calls->connection == connection)
        emit opened();
}

void DaemonClient::onAnswer() {
    m_isAsking = false;
    m_isSilent = false;
    m_silence.stop();
    if (!m_nextQuestion.isActive())
        m_nextQuestion.start();
}

// A service that hangs keeps its connections open, and what it said last would look like the present
// state for ever. This question goes through all of the service, and leaves nothing in its log. Any
// answer will do, also that of an older service that doesn't know the question.
void DaemonClient::askWhetherItAnswers() {
    m_isAsking = true;
    m_silence.start();
    getTunnelStatus().then(this, [this, era = m_era](const auto &) {
        if (isConnected() && era == m_era)
            onAnswer();
    });
}

void DaemonClient::drop(bool planned) {
    m_isAsking = false;
    m_nextQuestion.stop();
    m_silence.stop();
    if (planned)
        m_retry.stop();
    else
        m_retry.start();
    // From here on there is no connection, also for those who hear now that their call has failed.
    if (auto *connection = std::exchange(m_calls->connection, nullptr)) {
        connection->close();
        connection->deleteLater();
    }
    emit closed(planned);
}

} // namespace krtek::service
