// SPDX-License-Identifier: GPL-3.0-or-later
// The rows and texts of the pages for ping and DNS check.
#pragma once

#include "tools/tool-texts.h"

#include <QVariantList>

namespace krtek::tools {

struct RouteRow {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(QString iconName MEMBER iconName)
    Q_PROPERTY(bool isBlocked MEMBER isBlocked)
    Q_PROPERTY(QString title MEMBER title)
    Q_PROPERTY(QString family MEMBER family)
    Q_PROPERTY(QVariantList details MEMBER details)
    Q_PROPERTY(QString server MEMBER server)
    Q_PROPERTY(bool isServerKnown MEMBER isServerKnown)

public:
    QString key{};
    QString iconName{};
    bool isBlocked = false; // the icon is pink
    QString title{};
    QString family{};       // only when IPv4 and IPv6 went different ways
    QVariantList details{}; // of Detail
    QString server{};       // only for DNS
    bool isServerKnown = false;

    bool operator==(const RouteRow &) const = default;
};

struct ProbeRow {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(QString number MEMBER number)
    Q_PROPERTY(QString text MEMBER text)
    Q_PROPERTY(bool isError MEMBER isError)

public:
    QString key{};
    QString number{}; // "seq=1", or empty for a change of the network
    QString text{};
    bool isError = false;

    bool operator==(const ProbeRow &) const = default;
};

struct AnswerRow {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(QString family MEMBER family)
    Q_PROPERTY(QString status MEMBER status)
    Q_PROPERTY(bool succeeded MEMBER succeeded)
    Q_PROPERTY(QString detail MEMBER detail)
    Q_PROPERTY(QStringList addresses MEMBER addresses)
    Q_PROPERTY(bool isEmpty MEMBER isEmpty)

public:
    QString key{};
    QString family{};
    QString status{};
    bool succeeded = false;
    QString detail{};
    QStringList addresses{};
    bool isEmpty = false; // "No records"

    bool operator==(const AnswerRow &) const = default;
};

struct PingPage {
    Q_GADGET
    Q_PROPERTY(bool isAvailable MEMBER isAvailable)
    Q_PROPERTY(QString text MEMBER text)
    Q_PROPERTY(bool isRunning MEMBER isRunning)
    Q_PROPERTY(bool isInvalid MEMBER isInvalid)
    Q_PROPERTY(QString routeNote MEMBER routeNote)
    Q_PROPERTY(bool hasResults MEMBER hasResults)
    Q_PROPERTY(QString destination MEMBER destination)
    Q_PROPERTY(QString firstRoute MEMBER firstRoute)
    Q_PROPERTY(bool hasRouteChanged MEMBER hasRouteChanged)
    Q_PROPERTY(QString counts MEMBER counts)
    Q_PROPERTY(QString average MEMBER average)
    Q_PROPERTY(QString leftOut MEMBER leftOut)
    Q_PROPERTY(QString message MEMBER message)
    Q_PROPERTY(QString spoken MEMBER spoken)

public:
    bool isAvailable = true;
    QString text{};
    bool isRunning = false;
    bool isInvalid = false;
    QString routeNote{}; // takes the place of the route while there is none
    bool hasResults = false;
    QString destination{};
    // Above the packets. It has its space from the start, but says something only once there was another route.
    QString firstRoute{};
    bool hasRouteChanged = false;
    QString counts{}; // only at the end, as the average
    QString average{};
    QString leftOut{};
    QString message{};
    QString spoken{}; // what a screen reader says when the route is known, and at the end

    bool operator==(const PingPage &) const = default;
};
PingPage pingPage(const PingState &state, networks::Supported support, const Catalog &catalog);
QList<RouteRow> pingRouteRows(const PingState &state, const Catalog &catalog);
QList<ProbeRow> probeRows(const PingState &state, const Catalog &catalog);

struct DnsCheckPage {
    Q_GADGET
    Q_PROPERTY(bool isAvailable MEMBER isAvailable)
    Q_PROPERTY(QString text MEMBER text)
    Q_PROPERTY(bool isRunning MEMBER isRunning)
    Q_PROPERTY(bool isInvalid MEMBER isInvalid)
    Q_PROPERTY(QString routeNote MEMBER routeNote)
    Q_PROPERTY(bool hasAnswers MEMBER hasAnswers)
    Q_PROPERTY(QString errorText MEMBER errorText)
    Q_PROPERTY(QString latency MEMBER latency)
    Q_PROPERTY(QString spoken MEMBER spoken)

public:
    bool isAvailable = true;
    QString text{};
    bool isRunning = false;
    bool isInvalid = false;
    QString routeNote{};
    bool hasAnswers = false;
    QString errorText{}; // instead of answers
    QString latency{};
    QString spoken{}; // the way and the answers, for a screen reader

    bool operator==(const DnsCheckPage &) const = default;
};
DnsCheckPage dnsCheckPage(const DnsCheckState &state, networks::Supported support,
                          const Catalog &catalog);
QList<RouteRow> dnsRouteRows(const DnsCheckState &state, const Catalog &catalog);
QList<AnswerRow> answerRows(const DnsCheckState &state, const Catalog &catalog);

} // namespace krtek::tools
