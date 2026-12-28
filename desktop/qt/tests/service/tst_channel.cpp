// SPDX-License-Identifier: GPL-3.0-or-later
// The workarounds for Qt GRPC, each against the server of the fake service. It refuses a call without
// :authority as the real one does.
#include "channel.h"
#include "connection.h"
#include "fake-service.h"
#include "status-message.h"

#include <QDir>
#include <QFile>
#include <QGrpcHttp2Channel>
#include <QSignalSpy>
#include <QTest>

#include <unistd.h>

using namespace Qt::StringLiterals;
using namespace krtek::service;

class ChannelTest : public QObject {
    Q_OBJECT

private slots:
    void init() { m_service.start(); }
    void cleanup() { m_service.kill(); }

    void reachesASocketByItsPath() {
        const QStringList before = QDir::temp().entryList();
        const auto reply = ask(openChannel(m_service.socket()));
        QVERIFY(reply->read<google::protobuf::StringValue>());
        QCOMPARE(QDir::temp().entryList(), before); // the folder with the link is gone
    }

    void handsOverMessageAndDetails() {
        m_service.control(u"fail"_s, {{u"call"_s, u"GetCurrentVersion"_s},
                                      {u"code"_s, u"NOT_FOUND"_s},
                                      {u"message"_s, u"Custom list not found, 100%"_s},
                                      {u"details"_s, u"a2V5AA=="_s}});
        QGrpcStatus status;
        const auto reply = ask(openChannel(m_service.socket()), &status);
        QCOMPARE(status.code(), QtGrpc::StatusCode::NotFound);
        QCOMPARE(decodeStatusMessage(status.message()), u"Custom list not found, 100%"_s);
        QCOMPARE(statusDetails(*reply), "key\0"_ba);
    }

    void takesLargeMessages() {
        m_service.control(u"answer"_s, {{u"call"_s, u"GetCurrentVersion"_s},
                                        {u"type"_s, u"StringValue"_s},
                                        {u"value"_s, u"x"_s.repeated(5 * 1024 * 1024)}});
        const auto reply = ask(openChannel(m_service.socket()));
        const auto message = reply->read<google::protobuf::StringValue>();
        QVERIFY(message);
        QCOMPARE(message->value().size(), 5 * 1024 * 1024);
    }

    void trustsOnlyTheSocketOfTheRightUser() {
        QVERIFY(!socketProblem(m_service.socket(), getuid()));
        QVERIFY(!socketProblem(m_service.socket(), {}));
        QVERIFY(socketProblem(m_service.socket(), getuid() + 1));
        QVERIFY(socketProblem(u"/no/such/socket"_s, {}));
        QVERIFY(socketProblem({}, {}));
        // The owner of what a link leads to counts. For root the link itself would do too.
        const QString link = QDir::temp().filePath(u"link"_s);
        QVERIFY(QFile::link(u"/etc/passwd"_s, link));
        QVERIFY(!socketProblem(link, 0));
        QVERIFY(socketProblem(link, getuid() + 1));
    }

private:
    std::unique_ptr<QGrpcCallReply> ask(std::shared_ptr<QGrpcHttp2Channel> channel,
                                        QGrpcStatus *status = nullptr) {
        m_client.attachChannel(std::move(channel));
        auto reply = m_client.GetCurrentVersion({});
        QSignalSpy finished(reply.get(), &QGrpcCallReply::finished);
        if (!finished.wait(20'000))
            qFatal("The call gets no answer");
        const auto result = finished[0][0].value<QGrpcStatus>();
        if (status)
            *status = result;
        else if (!result.isOk())
            qFatal("The call fails: %ls", qUtf16Printable(result.message()));
        return reply;
    }

    FakeService m_service;
    Connection::Management m_client;
};

QTEST_GUILESS_MAIN(ChannelTest)
#include "tst_channel.moc"
