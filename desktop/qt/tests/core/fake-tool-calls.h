// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "tools/tool-calls.h"

#include <QPromise>

#include <functional>

namespace krtek::tools {

// Stands in for the service and for `ping`. Each question is answered at once by a function of the
// test, or later when that gives nothing.
class FakeToolCalls : public ToolCalls {
public:
    using RouteAnswer = Result<networks::Route, networks::ToolError>;
    using DnsAnswers = Result<QList<networks::DnsAnswer>, networks::ToolError>;

    std::function<std::optional<RouteAnswer>()> route = [] { return networks::Route(); };
    std::function<std::optional<DnsAnswers>()> dns = [] { return QList<networks::DnsAnswer>(); };
    std::function<std::optional<PingProbe>()> probe = [] { return PingProbe(); };

    QStringList domains;
    QStringList pinged;
    int stops = 0;
    // The questions that are still open.
    QPromise<PingProbe> openProbe;
    QPromise<DnsAnswers> openDns;

    Answer<networks::Route> inspectPingRoute(const QString &) override {
        return QtFuture::makeReadyValueFuture(*route());
    }
    Answer<QList<networks::DnsAnswer>> runDnsCheck(const QString &domain) override {
        domains << domain;
        return answer(dns(), openDns);
    }
    QFuture<PingProbe> ping(const QString &address) override {
        pinged << address;
        return answer(probe(), openProbe);
    }
    void stopPing() override { ++stops; }

private:
    template <typename Value>
    static QFuture<Value> answer(const std::optional<Value> &value, QPromise<Value> &open) {
        if (value)
            return QtFuture::makeReadyValueFuture(*value);
        open = QPromise<Value>();
        open.start();
        return open.future();
    }
};

template <typename Value> void settle(QPromise<Value> &promise, const Value &value) {
    promise.addResult(value);
    promise.finish();
}

} // namespace krtek::tools
