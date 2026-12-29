// SPDX-License-Identifier: GPL-3.0-or-later
#include "tunnel-conversions.h"

#include <QMetaEnum>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::service;

namespace {

rpc::TunnelState errorState(const rpc::ErrorState &error) {
    rpc::TunnelState::Error wrapped;
    wrapped.setErrorState(error);
    rpc::TunnelState state;
    state.setError(wrapped);
    return state;
}

rpc::ErrorState errorWith(rpc::ErrorState::Cause cause) {
    rpc::ErrorState error;
    error.setCause(cause);
    return error;
}

rpc::Endpoint endpoint(const QString &address, rpc::TransportProtocol protocol) {
    rpc::Endpoint endpoint;
    endpoint.setAddress(address);
    endpoint.setProtocol(protocol);
    return endpoint;
}

rpc::TunnelStateRelayInfo relayInfo() {
    rpc::ObfuscationEndpoint single;
    single.setEndpoint(endpoint(u"192.0.2.3:443"_s, rpc::TransportProtocol::TCP));
    single.setObfuscationType(rpc::ObfuscationEndpoint::ObfuscationType::UDP2TCP);
    rpc::ObfuscationInfo obfuscation;
    obfuscation.setSingle(single);
    rpc::TunnelEndpoint to;
    to.setAddress(u"192.0.2.1:51820"_s);
    to.setQuantumResistant(true);
    to.setDaita(true);
    to.setObfuscation(obfuscation);
    to.setEntryEndpoint(endpoint(u"192.0.2.2:51820"_s, rpc::TransportProtocol::UDP));
    rpc::GeoIpLocation location;
    location.setCountry(u"Sweden"_s);
    location.setHostname(u"se-got-wg-001"_s);
    location.setMullvadExitIp(true);
    rpc::TunnelStateRelayInfo info;
    info.setTunnelEndpoint(to);
    info.setLocation(location);
    return info;
}

} // namespace

class TunnelConversionsTest : public QObject {
    Q_OBJECT

private slots:
    void readsDisconnected() {
        rpc::GeoIpLocation location;
        location.setIpv4(u"198.51.100.7"_s);
        location.setCountry(u"Sweden"_s);
        location.setCity(u"Malmo"_s);
        location.setLatitude(55.6);
        rpc::TunnelState::Disconnected disconnected;
        disconnected.setLockedDown(true);
        rpc::TunnelState state;
        state.setDisconnected(disconnected);
        QCOMPARE(readTunnelState(state),
                 (tunnel::State{.phase = tunnel::Phase::Disconnected, .lockedDown = true}));
        disconnected.setDisconnectedLocation(location);
        state.setDisconnected(disconnected);
        QCOMPARE(readTunnelState(state)->location, (tunnel::Location{.ipv4 = u"198.51.100.7"_s,
                                                                     .country = u"Sweden"_s,
                                                                     .city = u"Malmo"_s,
                                                                     .latitude = 55.6}));
    }

    void readsConnected() {
        rpc::FeatureIndicators features;
        features.setActiveFeatures({rpc::FeatureIndicator::DAITA, rpc::FeatureIndicator(99)});
        rpc::TunnelState::Connected connected;
        connected.setRelayInfo(relayInfo());
        connected.setFeatureIndicators(features);
        rpc::TunnelState from;
        from.setConnected(connected);
        const auto state = readTunnelState(from);
        QVERIFY(state);
        QCOMPARE(state->phase, tunnel::Phase::Connected);
        QCOMPARE(state->features, (QList{tunnel::Feature::Daita, tunnel::Feature::Unknown}));
        using tunnel::Protocol;
        const tunnel::Relay expected{
            .endpoint = {u"192.0.2.1:51820"_s, Protocol::Udp},
            .quantumResistant = true,
            .daita = true,
            .obfuscation = tunnel::ObfuscationEndpoint{{u"192.0.2.3:443"_s, Protocol::Tcp},
                                                       tunnel::Obfuscation::Udp2Tcp},
            .entry = tunnel::Endpoint{u"192.0.2.2:51820"_s, Protocol::Udp},
            .location = tunnel::Location{
                .country = u"Sweden"_s, .hostname = u"se-got-wg-001"_s, .mullvadExitIp = true}};
        QCOMPARE(state->relay, expected);

        // Connected to nothing is no state.
        rpc::TunnelState nowhere;
        nowhere.setConnected(rpc::TunnelState::Connected());
        QVERIFY(nowhere.hasConnected());
        QVERIFY(!readTunnelState(nowhere));
    }

    void readsConnectingWithAndWithoutAServer() {
        rpc::TunnelState from;
        from.setConnecting({});
        QCOMPARE(readTunnelState(from), (tunnel::State{.phase = tunnel::Phase::Connecting}));
        rpc::TunnelState::Connecting connecting;
        connecting.setRelayInfo(relayInfo());
        from.setConnecting(connecting);
        QCOMPARE(readTunnelState(from)->relay->endpoint.address, u"192.0.2.1:51820"_s);
    }

    void readsDisconnecting() {
        const auto after = [](rpc::AfterDisconnect value) {
            rpc::TunnelState::Disconnecting disconnecting;
            disconnecting.setAfterDisconnect(value);
            rpc::TunnelState from;
            from.setDisconnecting(disconnecting);
            const auto state = readTunnelState(from).value();
            return state.phase == tunnel::Phase::Disconnecting ? int(state.afterDisconnect) : -1;
        };
        QCOMPARE(after(rpc::AfterDisconnect::NOTHING), int(tunnel::AfterDisconnect::Nothing));
        QCOMPARE(after(rpc::AfterDisconnect::BLOCK), int(tunnel::AfterDisconnect::Block));
        QCOMPARE(after(rpc::AfterDisconnect::RECONNECT), int(tunnel::AfterDisconnect::Reconnect));
        QCOMPARE(after(rpc::AfterDisconnect(9)), int(tunnel::AfterDisconnect::Unknown));
    }

    void isNothingWithoutAState() {
        QVERIFY(!readTunnelState({}));
        rpc::TunnelState from;
        from.setError({});
        QVERIFY(!readTunnelState(from));
    }

    // Each cause has one of its own, except those of Android. Their event is dropped.
    void readsEveryCause() {
        using From = rpc::ErrorState::Cause;
        const QSet android{From::NOT_PREPARED, From::OTHER_ALWAYS_ON_APP,
                           From::OTHER_LEGACY_ALWAYS_ON_VPN, From::INVALID_DNS_SERVERS,
                           From::INVALID_IPV6_CONFIG};
        const auto causes = QMetaEnum::fromType<From>();
        QSet<tunnel::ErrorCause> seen;
        for (int i = 0; i < causes.keyCount(); ++i) {
            const auto cause = From(causes.value(i));
            const auto state = readTunnelState(errorState(errorWith(cause)));
            QCOMPARE(state.has_value(), !android.contains(cause));
            if (state)
                seen << state->error.cause;
        }
        QCOMPARE(seen.size(), causes.keyCount() - android.size());
        QVERIFY(!seen.contains(tunnel::ErrorCause::Unknown));

        // A newer one still shows that there is an error.
        const auto newer = readTunnelState(errorState(errorWith(From(99))));
        QCOMPARE(newer->phase, tunnel::Phase::Error);
        QCOMPARE(newer->error.cause, tunnel::ErrorCause::Unknown);
    }

    void readsTheDetailsOfAnError() {
        using Cause = rpc::ErrorState::Cause;
        rpc::ErrorState::FirewallPolicyError locked;
        locked.setType(rpc::ErrorState::FirewallPolicyError::ErrorType::LOCKED);
        locked.setLockName(u"other"_s);
        locked.setLockPid(42);
        const tunnel::FirewallError expected{tunnel::FirewallErrorKind::Locked, u"other"_s, 42};
        const auto details = [](const rpc::ErrorState &error) {
            return readTunnelState(errorState(error)).value().error;
        };

        auto error = errorWith(Cause::SET_FIREWALL_POLICY_ERROR);
        error.setPolicyError(locked);
        QCOMPARE(details(error).policyError, expected);
        QVERIFY(!details(error).blockingError);
        error.setBlockingError(locked);
        QCOMPARE(details(error).blockingError, expected);

        error = errorWith(Cause::CREATE_TUNNEL_DEVICE);
        QVERIFY(!details(error).osError);
        error.setCreateTunnelError(-5);
        QCOMPARE(details(error).osError, -5);

        error = errorWith(Cause::AUTH_FAILED);
        error.setAuthFailedError(rpc::ErrorState::AuthFailedError::TOO_MANY_CONNECTIONS);
        QCOMPARE(details(error).authFailure, tunnel::AuthFailure::TooManyConnections);

        error = errorWith(Cause::TUNNEL_PARAMETER_ERROR);
        using From = rpc::ErrorState::GenerationError;
        using To = tunnel::ParameterError;
        const QList<std::pair<From, To>> expectations{
            {From::NO_MATCHING_RELAY, To::NoMatchingRelay},
            {From::NO_MATCHING_RELAY_ENTRY, To::NoMatchingRelay},
            {From::NO_MATCHING_RELAY_EXIT, To::NoMatchingRelay},
            {From::NO_MATCHING_BRIDGE_RELAY, To::NoMatchingBridgeRelay},
            {From::CUSTOM_TUNNEL_HOST_RESOLUTION_ERROR, To::CustomTunnelHostResolution},
            {From::NETWORK_IPV4_UNAVAILABLE, To::Ipv4Unavailable},
            {From::NETWORK_IPV6_UNAVAILABLE, To::Ipv6Unavailable},
            {From(99), To::Unknown}};
        for (const auto &[from, to] : expectations) {
            error.setParameterError(from);
            QCOMPARE(details(error).parameterError, to);
        }
    }

    // Split tunneling was shown as "Automatic multihop" by the old app.
    void keepsEveryFeatureApart() {
        const auto from = QMetaEnum::fromType<rpc::FeatureIndicator>();
        for (int i = 0; i < from.keyCount(); ++i) {
            rpc::FeatureIndicators features;
            features.setActiveFeatures({rpc::FeatureIndicator(from.value(i))});
            rpc::TunnelState::Connecting connecting;
            connecting.setFeatureIndicators(features);
            rpc::TunnelState state;
            state.setConnecting(connecting);
            const auto feature = readTunnelState(state)->features.value(0);
            const char *name = QMetaEnum::fromType<tunnel::Feature>().valueToKey(int(feature));
            QCOMPARE(QString::fromLatin1(name).toUpper(),
                     QString::fromLatin1(from.key(i)).remove(u'_'));
        }
    }

    void writesTheProtocol() {
        for (const auto protocol : {tunnel::Protocol::Udp, tunnel::Protocol::Tcp})
            QCOMPARE(readProtocol(writeProtocol(protocol)), protocol);
        QCOMPARE(readProtocol(rpc::TransportProtocol(9)), tunnel::Protocol::Unknown);
    }
};

QTEST_GUILESS_MAIN(TunnelConversionsTest)
#include "tst_tunnel-conversions.moc"
