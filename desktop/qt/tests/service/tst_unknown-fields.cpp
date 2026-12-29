// SPDX-License-Identifier: GPL-3.0-or-later
// Saving settings must return what a newer service has stored and this version doesn't know.
// These tests show that Qt Protobuf keeps it, which the store of the settings relies on.
#include "management_interface.qpb.h"

#include <QGrpcHttp2Channel>
#include <QProtobufSerializer>
#include <QTest>

#include <algorithm>

using namespace Qt::StringLiterals;
namespace rpc = mullvad_daemon::management_interface;

namespace {

// The encoding of protobuf, for numbers below 16384.
QByteArray varint(int value) {
    return value < 128 ? QByteArray(1, char(value))
                       : QByteArray(1, char((value & 127) | 128)) + char(value >> 7);
}
QByteArray tag(int field, int wireType) {
    return varint(field << 3 | wireType);
}
QByteArray number(int field, int value) {
    return tag(field, 0) + varint(value);
}
QByteArray bytes(int field, const QByteArray &value) {
    return tag(field, 2) + varint(int(value.size())) + value;
}

// The same field twice, as in a list. Fields with different numbers change their order, see below.
const QByteArray unknown = bytes(102, "new") + bytes(102, "twice");

const QByteArray rule = bytes(1, "rule") + bytes(4, "10.0.0.0/8") + unknown;
const QByteArray splitDns = number(1, 1) + bytes(2, "home.arpa") + unknown;
const QByteArray conditions = number(1, 1) + number(2, 1) + bytes(4, "10.0.0.0/8") + unknown;
const QByteArray tunnel = bytes(1, "id") + number(2, 1) + bytes(3, "10.0.0.0/8") +
                          bytes(14, conditions) + bytes(15, bytes(1, "parameters") + number(9, 1)) +
                          bytes(16, "new");

template <typename Message> Message read(const QByteArray &data) {
    QProtobufSerializer serializer;
    Message message;
    if (!message.deserialize(&serializer, data))
        qFatal("Can't read the test data: %ls", qUtf16Printable(serializer.lastErrorString()));
    return message;
}

QByteArray write(const QProtobufMessage &message) {
    QProtobufSerializer serializer;
    return message.serialize(&serializer);
}

} // namespace

class UnknownFieldsTest : public QObject {
    Q_OBJECT

private slots:
    void survive_data() {
        QTest::addColumn<QByteArray>("stored");
        QTest::newRow("none") << number(1, 1);
        QTest::newRow("a number") << number(1, 1) + number(100, 300);
        QTest::newRow("64 bits") << number(1, 1) + tag(100, 1) + "8 bytes!"_ba;
        QTest::newRow("32 bits") << number(1, 1) + tag(100, 5) + "four"_ba;
        QTest::newRow("in the settings") << number(1, 1) + unknown;
        QTest::newRow("in a list") << bytes(2, rule) + bytes(2, "") + bytes(2, rule);
        QTest::newRow("in a part") << bytes(4, splitDns);
        QTest::newRow("in a part of a list") << bytes(5, tunnel);
        QTest::newRow("everywhere") << number(1, 1) + bytes(2, rule) + number(3, 0) +
                                           bytes(4, splitDns) + bytes(5, tunnel) + unknown;
        // Not unknown fields, but as easy to lose.
        QTest::newRow("a set false") << number(3, 0);
        QTest::newRow("empty parts") << bytes(4, "") + bytes(5, bytes(14, "") + bytes(15, ""));
        QTest::newRow("value of an enum") << bytes(5, bytes(14, number(2, 9)));
        QTest::newRow("bytes that are no text") << bytes(2, bytes(5, "\xff\xfe"));
    }

    void survive() {
        QFETCH(QByteArray, stored);
        QCOMPARE(write(read<rpc::LocalNetworkAccess>(stored)).toHex(' '), stored.toHex(' '));
    }

    // From the answer or event of the service into the request that compares and sets.
    void surviveTheWayIntoAnUpdate() {
        const QByteArray stored = bytes(2, rule) + bytes(5, tunnel) + unknown;
        const QByteArray settings = number(3, 1) + bytes(15, stored) + unknown;
        QCOMPARE(write(read<rpc::Settings>(settings)).toHex(' '), settings.toHex(' '));

        rpc::LocalNetworkPolicyUpdate update;
        update.setExpected(read<rpc::Settings>(settings).localNetworkAccess());
        QCOMPARE(write(update.expected()).toHex(' '), stored.toHex(' '));
        QCOMPARE(write(read<rpc::LocalNetworkPolicyUpdate>(write(update)).expected()).toHex(' '),
                 stored.toHex(' '));
    }

    void surviveAChange() {
        const QByteArray stored = number(1, 1) + bytes(2, rule) + bytes(5, tunnel) + unknown;
        auto policy = read<rpc::LocalNetworkAccess>(stored);

        policy.setEnabled(false);
        auto rules = policy.rules();
        rules[0].setName(u"name"_s);
        policy.setRules(rules);
        auto tunnels = policy.homeTunnels();
        auto changed = tunnels[0].conditions();
        changed.setEnabled(false);
        tunnels[0].setConditions(changed);
        tunnels[0].setRoutedPrefixes({});
        policy.setHomeTunnels(tunnels);

        const QByteArray newRule =
            bytes(1, "rule") + bytes(2, "name") + bytes(4, "10.0.0.0/8") + unknown;
        const QByteArray newConditions = number(2, 1) + bytes(4, "10.0.0.0/8") + unknown;
        const QByteArray newTunnel = bytes(1, "id") + number(2, 1) + bytes(14, newConditions) +
                                     bytes(15, bytes(1, "parameters") + number(9, 1)) +
                                     bytes(16, "new");
        QCOMPARE(write(policy).toHex(' '),
                 (bytes(2, newRule) + bytes(5, newTunnel) + unknown).toHex(' '));
        QCOMPARE(write(read<rpc::LocalNetworkAccess>(stored)).toHex(' '), stored.toHex(' '));
    }

    // They come after the known ones, so the bytes can differ from those that were read.
    void moveBehindKnownFields() {
        const auto settings = read<rpc::Settings>(bytes(2, "between") + number(3, 1));
        QCOMPARE(write(settings).toHex(' '), (number(3, 1) + bytes(2, "between")).toHex(' '));
    }

    // The channel has a serializer of its own.
    void surviveInTheChannel() {
        const QGrpcHttp2Channel http2(QUrl(u"unix:///no/such/socket"_s));
        const QAbstractGrpcChannel &channel = http2;
        const auto serializer = channel.serializer();
        const QByteArray stored = bytes(5, tunnel) + unknown;
        rpc::LocalNetworkAccess policy;
        QVERIFY(policy.deserialize(serializer.get(), stored));
        QCOMPARE(policy.serialize(serializer.get()).toHex(' '), stored.toHex(' '));
    }

    // Qt keeps them in a hash, so their order is another one in each run of the program. The same
    // settings can have different bytes: compare the messages, not their bytes or a hash of them.
    void haveNoOrder() {
        const QByteArray one = number(100, 1), two = number(101, 2), three = bytes(102, "3");
        const auto policy = read<rpc::LocalNetworkAccess>(one + two + three);
        auto numbers = policy.unknownFieldNumbers();
        std::ranges::sort(numbers);
        QCOMPARE(numbers, (QList<qint32>{100, 101, 102}));
        QCOMPARE(write(policy).size(), (one + two + three).size());
        QCOMPARE(read<rpc::LocalNetworkAccess>(write(policy)), policy);
        QCOMPARE(read<rpc::LocalNetworkAccess>(three + one + two), policy);
    }

    void countWhenMessagesAreCompared() {
        const auto known = read<rpc::LocalNetworkAccess>(bytes(5, bytes(1, "id")));
        const auto more = read<rpc::LocalNetworkAccess>(bytes(5, bytes(1, "id") + unknown));
        QCOMPARE_NE(more, known);

        // So a setter doesn't take such a message for the one it already has.
        rpc::Settings settings;
        settings.setLocalNetworkAccess(known);
        settings.setLocalNetworkAccess(more);
        QCOMPARE(settings.localNetworkAccess(), more);
    }
};

QTEST_GUILESS_MAIN(UnknownFieldsTest)
#include "tst_unknown-fields.moc"
