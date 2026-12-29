// SPDX-License-Identifier: GPL-3.0-or-later
#include "fake-service.h"

#include <QDir>
#include <QJsonArray>
#include <QJsonDocument>
#include <QLocalSocket>
#include <QStandardPaths>

using namespace Qt::StringLiterals;

namespace {

constexpr int patience = 20'000;

} // namespace

FakeService::FakeService()
    : m_socket(QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation) + "/krtek"_L1) {
    m_process.setProcessChannelMode(QProcess::ForwardedErrorChannel);
}

FakeService::~FakeService() {
    if (m_process.state() != QProcess::NotRunning)
        kill();
}

void FakeService::start(const QString &scene, const QDateTime &now) {
    QStringList arguments{m_socket, u"--with-parent"_s, u"--scene"_s, scene};
    if (now.isValid())
        arguments << u"--now"_s << now.toUTC().toString(Qt::ISODate);
    m_process.start(QStringLiteral(FAKE_SERVICE), arguments);
    if (!m_process.waitForReadyRead(patience) || m_process.readLine() != "ready\n")
        qFatal("The fake service does not start");
}

void FakeService::stop() {
    m_process.terminate();
    if (!m_process.waitForFinished(patience))
        qFatal("The fake service does not stop");
}

void FakeService::kill() {
    m_process.kill();
    if (!m_process.waitForFinished(patience))
        qFatal("The fake service does not die");
}

QJsonValue FakeService::control(const QString &command, const QJsonObject &arguments) {
    QJsonObject question = arguments;
    question.insert("do"_L1, command);
    QLocalSocket socket;
    socket.connectToServer(m_socket + ".control"_L1);
    socket.write(QJsonDocument(question).toJson(QJsonDocument::Compact) + '\n');
    while (!socket.canReadLine()) {
        if (!socket.waitForReadyRead(patience))
            qFatal("The fake service does not answer to %ls", qUtf16Printable(command));
    }
    const QJsonObject answer = QJsonDocument::fromJson(socket.readLine()).object();
    if (!answer["ok"_L1].toBool())
        qFatal("The fake service refuses %ls: %ls", qUtf16Printable(command),
               qUtf16Printable(answer["error"_L1].toString()));
    return answer["value"_L1];
}

void FakeService::failNext(const QString &call, const QString &code, const QString &message) {
    control(u"fail"_s, {{u"call"_s, call}, {u"code"_s, code}, {u"message"_s, message}});
}

void FakeService::holdNext(const QString &call, int times) {
    control(u"hold"_s, {{u"call"_s, call}, {u"times"_s, times}});
}

void FakeService::delayNext(const QString &call, double seconds) {
    control(u"delay"_s, {{u"call"_s, call}, {u"seconds"_s, seconds}});
}

void FakeService::release(const QString &call) {
    control(u"release"_s, {{u"call"_s, call}});
}

QStringList FakeService::takeCalls() {
    QStringList names;
    for (const auto &call : control(u"calls"_s).toArray())
        names << call.toObject()["call"_L1].toString();
    return names;
}

QJsonValue FakeService::takeRequest(const QString &name) {
    QJsonValue request = QJsonValue::Undefined;
    for (const auto &call : control(u"calls"_s).toArray()) {
        if (call.toObject()["call"_L1] == name)
            request = call.toObject()["request"_L1];
    }
    return request;
}
