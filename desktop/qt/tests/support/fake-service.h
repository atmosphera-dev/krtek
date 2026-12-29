// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QDateTime>
#include <QJsonObject>
#include <QProcess>
#include <QStringList>

// The program in tests/fake-service, for one test. It ends with this object, and also if the test
// crashes. What is asked of it is described in its README.
class FakeService {
public:
    FakeService();
    ~FakeService();

    QString socket() const { return m_socket; }

    // Returns when it listens. With `now` its clock stands still at that moment.
    void start(const QString &scene = QStringLiteral("logged-in"), const QDateTime &now = {});
    void stop(); // as systemd does
    void kill(); // as a crash

    // Asks for something, such as "scene" or "fail". Any refusal ends the test.
    QJsonValue control(const QString &command, const QJsonObject &arguments = {});

    // Gives the revision of its last event, the status of the private networks.
    quint64 showScene(const QString &name) {
        return control(QStringLiteral("scene"), {{QStringLiteral("name"), name}}).toInteger();
    }
    void failNext(const QString &call, const QString &code, const QString &message = {});
    void holdNext(const QString &call, int times = 1);
    void release(const QString &call);
    void delayNext(const QString &call, double seconds);

    // The calls since the last question, in their order.
    QStringList takeCalls();
    // The request of the newest call with this name since the last question.
    QJsonValue takeRequest(const QString &call);

private:
    QString m_socket;
    QProcess m_process;
};
