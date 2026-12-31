// SPDX-License-Identifier: GPL-3.0-or-later
#include "tools/tool-pages.h"

using namespace Qt::StringLiterals;

namespace krtek::tools {
namespace {

RouteRow routeRow(const networks::Route &route, const QString &key, const Catalog &catalog) {
    RouteRow row{.key = key,
                 .iconName = routeIcon(route.kind),
                 .isBlocked = route.kind == networks::RouteKind::Blocked,
                 .title = routeTitle(route, catalog)};
    for (const Detail &detail : routeDetails(route, catalog))
        row.details << QVariant::fromValue(detail);
    return row;
}

QString routeNote(bool isAvailable, bool isRunning, const Catalog &catalog) {
    if (!isAvailable)
        return toolUnsupportedText(catalog);
    return catalog.text(isRunning ? translatable("tools-feature", "Finding route...")
                                  : translatable("tools-feature", "No probe yet"));
}

// The lines of all routes, one after the other. They are what appears on the page.
QStringList routeLines(const QList<RouteRow> &routes, const Catalog &catalog) {
    QStringList lines;
    for (const RouteRow &route : routes) {
        lines << route.title << route.family;
        for (const QVariant &detail : route.details)
            lines << detail.value<Detail>().text;
        if (!route.server.isEmpty())
            lines << catalog.text(translatable("tools-feature", "DNS server used")) << route.server;
    }
    return lines;
}

QStringList answerLines(const QList<AnswerRow> &answers, const Catalog &catalog) {
    QStringList lines;
    for (const AnswerRow &answer : answers) {
        lines << answer.family << answer.status << answer.detail << answer.addresses;
        if (answer.isEmpty)
            lines << catalog.text(translatable("tools-feature", "No records"));
    }
    return lines;
}

// Whether the route is the reason why nothing or no more was sent.
bool hasEndedIt(const PingState &state) {
    using enum networks::RouteKind;
    return state.route && (state.route->kind == Blocked ||
                           (state.route->kind == Unknown && state.probes.size() < pingPackets));
}

QString spokenLines(QStringList lines) {
    lines.removeAll(QString());
    return lines.join(u'\n');
}

} // namespace

PingPage pingPage(const PingState &state, networks::Supported support, const Catalog &catalog) {
    PingPage page{.isAvailable = support != networks::Supported::No,
                  .text = state.text,
                  .isRunning = state.isRunning,
                  .isInvalid = state.isInvalid,
                  .destination = state.destination.value_or(QString())};
    page.routeNote = routeNote(page.isAvailable, page.isRunning, catalog);
    if (state.message)
        page.message = pingMessageText(*state.message, state.reason, catalog);
    page.hasResults = page.isAvailable && ((state.destination && state.route) || state.message);
    page.hasRouteChanged = !state.changes.isEmpty();
    // If nothing was sent and it has ended, no packets will come.
    if (state.firstRoute && (state.isRunning || page.hasRouteChanged || !state.probes.isEmpty()))
        page.firstRoute = routeTitle(*state.firstRoute, catalog);
    if (state.destination && !state.isRunning) {
        const PingSummary summary = summarizeProbes(state.probes);
        page.counts = pingCountsText(summary, catalog);
        page.average = pingAverageText(summary, catalog);
        page.leftOut = pingLeftOutText(state.leftOut, catalog);
    }
    const QStringList route = routeLines(pingRouteRows(state, catalog), catalog);
    if (!page.isAvailable || (page.isRunning && !state.route))
        page.spoken = page.routeNote;
    else if (page.isRunning)
        page.spoken = spokenLines(route);
    else
        // It can have ended the run at once, so it was not read out before.
        page.spoken =
            spokenLines((hasEndedIt(state) ? route : QStringList()) +
                        QStringList{page.counts, page.average, page.leftOut, page.message});
    return page;
}

QList<RouteRow> pingRouteRows(const PingState &state, const Catalog &catalog) {
    return state.route ? QList{routeRow(*state.route, u"route"_s, catalog)} : QList<RouteRow>();
}

QList<ProbeRow> probeRows(const PingState &state, const Catalog &catalog) {
    QList<ProbeRow> rows;
    qsizetype told = 0;
    const auto tellChanges = [&](qsizetype before) {
        for (; told < state.changes.size() && state.changes[told].after <= before; ++told)
            rows << ProbeRow{.key = u"change %1"_s.arg(told),
                             .text = routeChangeText(state.changes[told], catalog)};
    };
    for (qsizetype i = 0; i < state.probes.size(); ++i) {
        tellChanges(i);
        const Detail result = pingProbeText(state.probes[i], catalog);
        rows << ProbeRow{.key = QString::number(i + 1),
                         .number = catalog.text(translatable("tools-feature", "seq=%(number)d"),
                                                {{u"number"_s, i + 1}}),
                         .text = result.text,
                         .isError = result.isError};
    }
    tellChanges(state.probes.size());
    return rows;
}

DnsCheckPage dnsCheckPage(const DnsCheckState &state, networks::Supported support,
                          const Catalog &catalog) {
    DnsCheckPage page{.isAvailable = support != networks::Supported::No,
                      .text = state.text,
                      .isRunning = state.isRunning,
                      .isInvalid = state.isInvalid};
    page.routeNote = routeNote(page.isAvailable, page.isRunning, catalog);
    page.hasAnswers = page.isAvailable && state.answers;
    if (!state.answers || !page.isAvailable) {
        if (page.isRunning || !page.isAvailable)
            page.spoken = page.routeNote;
        return page;
    }
    if (state.answers->isEmpty())
        page.errorText = state.error == networks::ToolError::Unsupported
                             ? toolUnsupportedText(catalog)
                             : dnsUnavailableText(catalog);
    if (const auto latency = dnsLatency(*state.answers))
        page.latency = millisecondsText(double(*latency), catalog);
    page.spoken =
        spokenLines(routeLines(dnsRouteRows(state, catalog), catalog) +
                    QStringList{page.errorText} + answerLines(answerRows(state, catalog), catalog));
    return page;
}

QList<RouteRow> dnsRouteRows(const DnsCheckState &state, const Catalog &catalog) {
    QList<RouteRow> rows;
    for (const DnsRoute &entry : dnsRoutes(state.answers.value_or(QList<networks::DnsAnswer>()))) {
        RouteRow row = routeRow(entry.route, QString::number(rows.size()), catalog);
        if (entry.ipv6)
            row.family = dnsFamilyText(*entry.ipv6, catalog);
        row.server = dnsServerText(entry, catalog);
        row.isServerKnown = entry.server.has_value();
        rows << row;
    }
    return rows;
}

QList<AnswerRow> answerRows(const DnsCheckState &state, const Catalog &catalog) {
    QList<AnswerRow> rows;
    for (const auto &answer : state.answers.value_or(QList<networks::DnsAnswer>())) {
        const bool succeeded = answer.responseCode == 0u;
        rows << AnswerRow{.key = QString::number(rows.size()),
                          .family = dnsFamilyText(answer.ipv6, catalog),
                          .status = dnsStatusText(answer, catalog),
                          .succeeded = succeeded,
                          .detail = dnsStatusDetail(answer, catalog),
                          .addresses = answer.addresses,
                          .isEmpty = succeeded && answer.addresses.isEmpty()};
    }
    return rows;
}

} // namespace krtek::tools
