// SPDX-License-Identifier: GPL-3.0-or-later
#include "status-message.h"

#include <QTest>

using namespace Qt::StringLiterals;

class StatusMessageTest : public QObject {
    Q_OBJECT

private slots:
    void decodes_data() {
        QTest::addColumn<QString>("sent");
        QTest::addColumn<QString>("message");
        QTest::newRow("spaces") << u"Custom%20list%20not%20found"_s << u"Custom list not found"_s;
        QTest::newRow("plain") << u"Aborted"_s << u"Aborted"_s;
        QTest::newRow("empty") << QString() << QString();
        QTest::newRow("percent sign") << u"100%25"_s << u"100%"_s;
        QTest::newRow("only once") << u"%2520"_s << u"%20"_s;
        QTest::newRow("UTF-8") << u"K%C3%B6ln %e2%82%ac"_s << u"K\u00f6ln \u20ac"_s;
    }

    void decodes() {
        QFETCH(QString, sent);
        QTEST(krtek::service::decodeStatusMessage(sent), "message");
    }
};

QTEST_APPLESS_MAIN(StatusMessageTest)
#include "tst_status-message.moc"
