// SPDX-License-Identifier: GPL-3.0-or-later
// "Anti-censorship", and the page with the port of each method.
#pragma once

#include "catalog.h"
#include "navigation-rules.h"
#include "settings-state.h"

namespace krtek::settings {

struct MethodRow {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(QString title MEMBER title)
    Q_PROPERTY(QString port MEMBER port)
    Q_PROPERTY(bool isChosen MEMBER isChosen)
    // For screen readers: the button to the page with the port, and how to get to it.
    Q_PROPERTY(QString openText MEMBER openText)
    Q_PROPERTY(QString help MEMBER help)

public:
    QString key{};
    QString title{};
    QString port{}; // empty for a method without one
    bool isChosen = false;
    QString openText{};
    QString help{};
    ObfuscationMode mode = ObfuscationMode::Auto;
    std::optional<Route> page{};

    bool operator==(const MethodRow &) const = default;
};

QList<MethodRow> methodRows(const Obfuscation &obfuscation, const Catalog &catalog);

struct PortPage {
    Q_GADGET
    Q_PROPERTY(QString title MEMBER title)
    Q_PROPERTY(QStringList help MEMBER help)
    Q_PROPERTY(QString helpIcon MEMBER helpIcon)
    // Those to choose from. 0 is any.
    Q_PROPERTY(QList<int> ports MEMBER ports)
    Q_PROPERTY(int port MEMBER port)
    Q_PROPERTY(bool takesOthers MEMBER takesOthers)
    // The port, if it is another one.
    Q_PROPERTY(QString otherPort MEMBER otherPort)
    Q_PROPERTY(QString placeholder MEMBER placeholder)
    Q_PROPERTY(QString footer MEMBER footer)

public:
    QString title{};
    QStringList help{};
    QString helpIcon{};
    QList<int> ports{};
    int port = 0;
    bool takesOthers = false;
    QString otherPort{};
    QString placeholder{};
    QString footer{};

    bool operator==(const PortPage &) const = default;
};

// `route` is one of the four pages with a port. The service tells the ranges for two of them.
PortPage portPage(Route route, const Obfuscation &obfuscation,
                  const QList<relays::PortRange> &ranges, const Catalog &catalog);
Obfuscation withPort(Obfuscation obfuscation, Route route, uint port);
// Nothing if the method can't use it.
std::optional<uint> portOf(Route route, const QString &text,
                           const QList<relays::PortRange> &ranges);

} // namespace krtek::settings
