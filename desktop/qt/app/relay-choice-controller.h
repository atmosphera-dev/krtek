// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "session.h"
#include "settings/settings-texts.h"

#include <qqmlregistration.h>

namespace krtek::app {

// DAITA and multihop, which both decide about the servers.
class RelayChoiceController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(QString daitaName READ daitaName CONSTANT)
    Q_PROPERTY(bool daita READ daita NOTIFY changed)
    // The number of a `settings::Multihop`, or -1.
    Q_PROPERTY(int multihop READ multihop NOTIFY changed)
    // Not if the app can't read which servers are chosen.
    Q_PROPERTY(bool canChange READ canChange NOTIFY changed)

public:
    explicit RelayChoiceController(Session &session) : m_session(session) {
        connect(&session.service, &service::ServiceState::settingsChanged, this,
                &RelayChoiceController::changed);
    }

    QString daitaName() const { return settings::daitaName; }
    bool daita() const { return stored().tunnelOptions.daita; }
    int multihop() const {
        return canChange() ? int(settings::relayChoiceOf(stored().relay).multihop) : -1;
    }
    bool canChange() const { return settings::canChooseRelays(stored().relay); }

    Q_INVOKABLE void setDaita(bool on) { m_session.mullvadSettings.setDaita(on); }
    Q_INVOKABLE void setMultihop(int mode) {
        m_session.mullvadSettings.changeRelays([mode](settings::RelayChoice newest) {
            newest.multihop = settings::Multihop(mode);
            return newest;
        });
    }

signals:
    void changed();

private:
    const settings::Settings &stored() const { return m_session.service.settings(); }

    Session &m_session;
};

} // namespace krtek::app
