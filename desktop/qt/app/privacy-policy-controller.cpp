// SPDX-License-Identifier: GPL-3.0-or-later
#include "privacy-policy-controller.h"

namespace krtek::app {

void PrivacyPolicyController::openRepository() {
    m_links.open(QUrl(QStringLiteral("https://github.com/atmosphera-dev/krtek")));
}

void PrivacyPolicyController::openMullvadPolicy() {
    m_links.open(QUrl(QStringLiteral("https://mullvad.net/help/privacy-policy/")));
}

} // namespace krtek::app
