// SPDX-License-Identifier: GPL-3.0-or-later
#include "rpc-types.h"

#include <QProtobufSerializer>
#include <QTest>

using namespace krtek::service;

class RegistrationTest : public QObject {
    Q_OBJECT

private slots:
    void readsAListOfAnEnum() {
        registerMessages();
        QProtobufSerializer serializer;
        rpc::FeatureIndicators features;
        // MULTIHOP and QUANTUM_RESISTANCE, as the service writes them.
        QVERIFY(features.deserialize(&serializer, QByteArray::fromHex("0a020100")));
        QCOMPARE(features.activeFeatures(), (QList{rpc::FeatureIndicator::MULTIHOP,
                                                   rpc::FeatureIndicator::QUANTUM_RESISTANCE}));
    }

    void canBeCalledAgain() { registerMessages(); }
};

QTEST_GUILESS_MAIN(RegistrationTest)
#include "tst_registration.moc"
