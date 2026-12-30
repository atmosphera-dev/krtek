// SPDX-License-Identifier: GPL-3.0-or-later
#include "launch-controller.h"

namespace krtek::app {

LaunchController::LaunchController(Session &session) : m_session(session) {
    connect(&session.serviceSwitch, &ServiceSwitch::changed, this, &LaunchController::changed);
    connect(&session.client, &service::DaemonClient::silentChanged, this,
            &LaunchController::changed);
}

void LaunchController::sendProblemReport() {
    m_session.navigation.push(Route::ProblemReport, {}, PageTransition::Show);
}

} // namespace krtek::app
