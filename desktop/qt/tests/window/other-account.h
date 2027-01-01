// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "app-for-tests.h"

#include <QJsonObject>

inline const QString otherNumber = QStringLiteral("4321432143214321");

inline QJsonObject deviceNamed(const QString &name) {
    return {{QStringLiteral("id"), name},
            {QStringLiteral("name"), name},
            {QStringLiteral("created"), QStringLiteral("2026-02-10T12:00:00Z")}};
}

// As after "krtek account login" with another account. The service doesn't log out in between.
inline void switchAccount(AppForTests &app, const QString &number = otherNumber) {
    const QJsonObject device{{QStringLiteral("account_number"), number},
                             {QStringLiteral("device"), deviceNamed(QStringLiteral("loud owl"))}};
    const QJsonObject state{{QStringLiteral("state"), QStringLiteral("LOGGED_IN")},
                            {QStringLiteral("device"), device}};
    const QJsonObject event{{QStringLiteral("cause"), QStringLiteral("LOGGED_IN")},
                            {QStringLiteral("new_state"), state}};
    app.service.control(
        QStringLiteral("event"),
        {{QStringLiteral("value"), QJsonObject{{QStringLiteral("device"), event}}}});
    QTRY_COMPARE(app.session.account.number(), number);
}
