// SPDX-License-Identifier: GPL-3.0-or-later
// From "Compare and set" in test/unit/private-networks/grpc-conversions.spec.ts, with numbers
// instead of hashes.
#include "network-conversions.h"
#include "policy-store.h"

#include <QProtobufSerializer>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::service;

namespace {

rpc::LocalNetworkAccess policyNamed(const QString &name) {
    rpc::LocalBypassRule rule;
    rule.setId_proto(u"00000000-0000-0000-0000-000000000001"_s);
    rule.setName(name);
    rpc::LocalNetworkAccess policy;
    policy.setRules({rule});
    return policy;
}

rpc::LocalNetworkAccess fromBytes(const QByteArray &data) {
    QProtobufSerializer serializer;
    rpc::LocalNetworkAccess policy;
    if (!policy.deserialize(&serializer, data))
        qFatal("Can't read the test data");
    return policy;
}

quint64 remember(PolicyStore &store, const rpc::LocalNetworkAccess &policy) {
    rpc::Settings settings;
    settings.setLocalNetworkAccess(policy);
    return store.remember(settings);
}

} // namespace

class PolicyStoreTest : public QObject {
    Q_OBJECT

private slots:
    void comparesWithTheExactStoredSettings() {
        PolicyStore store;
        const auto stored = policyNamed(u"Home"_s);
        auto policy = readPolicy(stored, remember(store, stored)).value();
        policy.enabled = true;
        const auto update = store.update(policy);
        QVERIFY(update);
        QCOMPARE(update.value().policy().enabled(), true);
        QCOMPARE(update.value().expected(), stored);
        QCOMPARE(store.expected(policy.snapshot), stored);
    }

    void refusesAChangeToSettingsThatAreNoLongerStored() {
        PolicyStore store;
        QCOMPARE(store.update({}).error(), networks::PolicyError::Conflict);
        const auto stored = policyNamed(u"Home"_s);
        const auto policy = readPolicy(stored, remember(store, stored)).value();
        remember(store, policyNamed(u"Other"_s));
        QCOMPARE(store.update(policy).error(), networks::PolicyError::Conflict);
        QVERIFY(!store.expected(policy.snapshot));
    }

    void countsOnlyWhenTheSettingsAreOtherOnes() {
        PolicyStore store;
        const quint64 first = remember(store, policyNamed(u"Home"_s));
        QCOMPARE_NE(first, 0u);
        QCOMPARE(remember(store, policyNamed(u"Home"_s)), first);
        const quint64 second = remember(store, policyNamed(u"Other"_s));
        QCOMPARE_GT(second, first);
        // The same content again is not the same moment: what was made for the first can't be saved.
        QCOMPARE_GT(remember(store, policyNamed(u"Home"_s)), second);
    }

    void seesAChangeOfAFieldItDoesNotKnow() {
        const QByteArray one = QByteArray::fromHex("a00601"), other = QByteArray::fromHex("a80602");
        PolicyStore store;
        const quint64 first = remember(store, fromBytes(one + other));
        // The order says nothing.
        QCOMPARE(remember(store, fromBytes(other + one)), first);
        QCOMPARE_NE(remember(store, fromBytes(one)), first);
    }

    // Qt makes a missing part when it is read, also in the copies of the message.
    void isNotConfusedByReading() {
        PolicyStore store;
        const auto stored = policyNamed(u"Home"_s);
        const quint64 first = remember(store, stored);
        QVERIFY(readPolicy(stored, first));
        QVERIFY(!store.expected(first)->hasSplitDns());
        QCOMPARE(remember(store, policyNamed(u"Home"_s)), first);
    }

    void worksWhenNothingWasEverStored() {
        PolicyStore store;
        auto policy = readPolicy({}, store.remember({})).value();
        policy.enabled = true;
        const auto update = store.update(policy);
        QVERIFY(update);
        QVERIFY(update.value().hasExpected());
        QCOMPARE(update.value().policy().enabled(), true);
    }
};

QTEST_GUILESS_MAIN(PolicyStoreTest)
#include "tst_policy-store.moc"
