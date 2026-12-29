// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusServiceWatcher>
#include <QObject>
#include <QVariantMap>

#include <functional>

namespace krtek::app {

// The desktop's own file dialog, through its portal. One at a time.
class FileChooser : public QObject {
    Q_OBJECT

public:
    enum class Outcome { Chosen, Cancelled, NoPortal };
    using Finished = std::function<void(Outcome outcome, const QString &path)>;

    explicit FileChooser(const QDBusConnection &bus, QObject *parent = nullptr);

    bool isOpen() const { return m_finished != nullptr; }
    // Asks for one file, whatever its type. False while another question is open.
    bool open(const Finished &finished);

private slots:
    void onResponse(uint code, const QVariantMap &results, const QDBusMessage &message);

private:
    void listenTo(const QString &request);
    void finish(Outcome outcome, const QString &path = {});

    QDBusConnection m_bus;
    QDBusServiceWatcher m_portal;
    bool m_isAccepted = false; // the portal has the question and owes the answer
    QString m_request;         // its object path
    Finished m_finished;
    int m_count = 0;
};

} // namespace krtek::app
