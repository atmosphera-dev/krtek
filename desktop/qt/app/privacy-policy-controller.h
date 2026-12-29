// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// "Privacy policy"
class PrivacyPolicyController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")

public:
    explicit PrivacyPolicyController(Session &session) : m_links(session.links) {}

    Q_INVOKABLE void openRepository();
    Q_INVOKABLE void openMullvadPolicy();

private:
    Links &m_links;
};

} // namespace krtek::app
