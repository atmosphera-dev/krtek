// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "tools/tool-calls.h"

#include <QObject>

namespace krtek::tools {

struct DnsCheckState {
    QString text{};
    bool isRunning = false;
    bool isInvalid = false;
    // Empty when the service could not say anything.
    std::optional<QList<networks::DnsAnswer>> answers{};
    std::optional<networks::ToolError> error{};
};

// One page for looking up a name.
class DnsCheckSession : public QObject {
    Q_OBJECT

public:
    explicit DnsCheckSession(ToolCalls &calls, QObject *parent = nullptr);

    const DnsCheckState &state() const { return m_state; }

    // Another text forgets the answers.
    void edit(const QString &text);
    void start();

signals:
    void changed();

private:
    ToolCalls &m_calls;
    DnsCheckState m_state;
};

struct DnsRoute {
    networks::Route route{};
    std::optional<QString> server{};
    // Only when IPv4 and IPv6 were asked in different ways.
    std::optional<bool> ipv6{};

    bool operator==(const DnsRoute &) const = default;
};
// One entry for each way that a question went, which is usually the same for both questions.
QList<DnsRoute> dnsRoutes(const QList<networks::DnsAnswer> &answers);

// The slower of the questions that a server was asked.
std::optional<quint64> dnsLatency(const QList<networks::DnsAnswer> &answers);

} // namespace krtek::tools
