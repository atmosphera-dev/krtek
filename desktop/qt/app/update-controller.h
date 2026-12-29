// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "desktop/update-page.h"
#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// Whether there is a newer version, and the way to its packages.
class UpdateController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::desktop::UpdatePage state READ state NOTIFY changed)

public:
    explicit UpdateController(Session &session);

    desktop::UpdatePage state() const;
    Q_INVOKABLE void openReleases();

signals:
    void changed();

private:
    Session &m_session;
};

} // namespace krtek::app
