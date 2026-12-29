// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "row-list.h"
#include "session.h"
#include "settings/obfuscation-pages.h"
#include "settings/settings-texts.h"

#include <qqmlregistration.h>

namespace krtek::app {

// "Anti-censorship".
class AntiCensorshipController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::RowList *methods READ methods CONSTANT)

public:
    explicit AntiCensorshipController(Session &session);

    RowList *methods() { return &m_methods; }

    Q_INVOKABLE void choose(int row);
    Q_INVOKABLE void openPage(int row);

private:
    void update();

    Session &m_session;
    RowsOf<settings::MethodRow> m_methods;
};

// The port of one of its methods.
class PortController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::settings::PortPage state READ state NOTIFY changed)

public:
    PortController(Session &session, const PageEntry &entry);

    const settings::PortPage &state() const { return m_state; }

    Q_INVOKABLE void choose(int port);
    Q_INVOKABLE QString digitsOf(const QString &text) const { return settings::digitsOf(text); }
    Q_INVOKABLE bool isPort(const QString &text) const { return portOf(text).has_value(); }
    Q_INVOKABLE void chooseOther(const QString &text);

signals:
    void changed();

private:
    void update();
    std::optional<uint> portOf(const QString &text) const;

    Session &m_session;
    const Route m_route;
    settings::PortPage m_state;
};

} // namespace krtek::app
