// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "parent-window.h"

#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusServiceWatcher>
#include <QObject>
#include <QVariantMap>

namespace krtek::app {

// One question to a portal of the desktop. The dialog that it may open belongs to the window. Ends with
// one of the signals after `accepted`, and none comes before the event loop runs again.
class PortalRequest : public QObject {
    Q_OBJECT

public:
    struct Question {
        QString portal{}; // such as "FileChooser"
        QString method{};
        QString subject{}; // the title or the link
        QVariantMap options{};
    };

    PortalRequest(const QDBusConnection &bus, const ClaimWindow &claimWindow, Question question,
                  QObject *parent = nullptr);

signals:
    // The portal has the question. One of the others follows.
    void accepted();
    // There is no such portal.
    void refused();
    void answered(uint code, const QVariantMap &results);
    // The portal has ended, and its dialog and the answer with it.
    void lost();

private slots:
    void onResponse(uint code, const QVariantMap &results, const QDBusMessage &message);

private:
    void ask(const QString &windowName);
    void listenTo(const QString &path);
    // Once, by the reply to the question or by the answer, whatever comes first.
    void accept();

    QDBusConnection m_bus;
    QDBusServiceWatcher m_portal;
    const Question m_question;
    QString m_path;
    bool m_isAccepted = false; // the portal has the question and owes the answer
    std::unique_ptr<WindowClaim> m_window;
};

} // namespace krtek::app
