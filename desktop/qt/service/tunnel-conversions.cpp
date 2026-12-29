// SPDX-License-Identifier: GPL-3.0-or-later
#include "tunnel-conversions.h"

namespace krtek::service {
namespace {

tunnel::Obfuscation readObfuscationType(rpc::ObfuscationEndpoint::ObfuscationType type) {
    using Type = rpc::ObfuscationEndpoint::ObfuscationType;
    switch (type) {
    case Type::UDP2TCP:
        return tunnel::Obfuscation::Udp2Tcp;
    case Type::SHADOWSOCKS:
        return tunnel::Obfuscation::Shadowsocks;
    case Type::QUIC:
        return tunnel::Obfuscation::Quic;
    case Type::LWO:
        return tunnel::Obfuscation::Lwo;
    }
    return tunnel::Obfuscation::Unknown;
}

tunnel::Feature readFeature(rpc::FeatureIndicator feature) {
    using enum tunnel::Feature;
    using From = rpc::FeatureIndicator;
    switch (feature) {
    case From::QUANTUM_RESISTANCE:
        return QuantumResistance;
    case From::MULTIHOP:
        return Multihop;
    case From::MULTIHOP_AUTO:
        return MultihopAuto;
    case From::SPLIT_TUNNELING:
        return SplitTunneling;
    case From::LOCKDOWN_MODE:
        return LockdownMode;
    case From::WIREGUARD_PORT:
        return WireGuardPort;
    case From::UDP_2_TCP:
        return Udp2Tcp;
    case From::SHADOWSOCKS:
        return Shadowsocks;
    case From::QUIC:
        return Quic;
    case From::LWO:
        return Lwo;
    case From::LAN_SHARING:
        return LanSharing;
    case From::DNS_CONTENT_BLOCKERS:
        return DnsContentBlockers;
    case From::CUSTOM_DNS:
        return CustomDns;
    case From::SERVER_IP_OVERRIDE:
        return ServerIpOverride;
    case From::CUSTOM_MTU:
        return CustomMtu;
    case From::DAITA:
        return Daita;
    }
    return Unknown;
}

QList<tunnel::Feature> readFeatures(const rpc::FeatureIndicators &indicators) {
    QList<tunnel::Feature> features;
    for (const auto feature : indicators.activeFeatures())
        features << readFeature(feature);
    return features;
}

tunnel::Endpoint readEndpoint(const rpc::Endpoint &endpoint) {
    return {.address = endpoint.address(), .protocol = readProtocol(endpoint.protocol())};
}

tunnel::Location readLocation(const rpc::GeoIpLocation &location) {
    return {
        .ipv4 = valueOf(location, &rpc::GeoIpLocation::hasIpv4, &rpc::GeoIpLocation::ipv4),
        .ipv6 = valueOf(location, &rpc::GeoIpLocation::hasIpv6, &rpc::GeoIpLocation::ipv6),
        .country = location.country(),
        .city = valueOf(location, &rpc::GeoIpLocation::hasCity, &rpc::GeoIpLocation::city),
        .hostname =
            valueOf(location, &rpc::GeoIpLocation::hasHostname, &rpc::GeoIpLocation::hostname),
        .entryHostname = valueOf(location, &rpc::GeoIpLocation::hasEntryHostname,
                                 &rpc::GeoIpLocation::entryHostname),
        .latitude = location.latitude(),
        .longitude = location.longitude(),
        .mullvadExitIp = location.mullvadExitIp(),
    };
}

std::optional<tunnel::Relay> readRelay(const rpc::TunnelStateRelayInfo &info) {
    if (!info.hasTunnelEndpoint())
        return {};
    const auto &from = info.tunnelEndpoint();
    tunnel::Relay relay{
        .endpoint = {.address = from.address(), .protocol = readProtocol(from.protocol())},
        .quantumResistant = from.quantumResistant(),
        .daita = from.daita(),
    };
    if (from.hasObfuscation() && from.obfuscation().hasSingle() &&
        from.obfuscation().single().hasEndpoint()) {
        const auto &single = from.obfuscation().single();
        relay.obfuscation = {.endpoint = readEndpoint(single.endpoint()),
                             .type = readObfuscationType(single.obfuscationType())};
    }
    if (from.hasEntryEndpoint())
        relay.entry = readEndpoint(from.entryEndpoint());
    if (info.hasLocation())
        relay.location = readLocation(info.location());
    return relay;
}

tunnel::FirewallError readFirewallError(const rpc::ErrorState::FirewallPolicyError &error) {
    using Error = rpc::ErrorState::FirewallPolicyError;
    using Type = rpc::ErrorState::FirewallPolicyError::ErrorType;
    switch (error.type()) {
    case Type::GENERIC:
        return {.kind = tunnel::FirewallErrorKind::Generic};
    case Type::LOCKED:
        return {.kind = tunnel::FirewallErrorKind::Locked,
                .lockName = valueOf(error, &Error::hasLockName, &Error::lockName),
                .lockPid = error.lockPid()};
    }
    return {};
}

tunnel::AuthFailure readAuthFailure(rpc::ErrorState::AuthFailedError error) {
    using From = rpc::ErrorState::AuthFailedError;
    switch (error) {
    case From::UNKNOWN:
        return tunnel::AuthFailure::Unknown;
    case From::INVALID_ACCOUNT:
        return tunnel::AuthFailure::InvalidAccount;
    case From::EXPIRED_ACCOUNT:
        return tunnel::AuthFailure::ExpiredAccount;
    case From::TOO_MANY_CONNECTIONS:
        return tunnel::AuthFailure::TooManyConnections;
    }
    return tunnel::AuthFailure::Unknown;
}

tunnel::ParameterError readParameterError(rpc::ErrorState::GenerationError error) {
    using From = rpc::ErrorState::GenerationError;
    switch (error) {
    case From::NO_MATCHING_RELAY:
    case From::NO_MATCHING_RELAY_ENTRY:
    case From::NO_MATCHING_RELAY_EXIT:
        return tunnel::ParameterError::NoMatchingRelay;
    case From::NO_MATCHING_BRIDGE_RELAY:
        return tunnel::ParameterError::NoMatchingBridgeRelay;
    case From::CUSTOM_TUNNEL_HOST_RESOLUTION_ERROR:
        return tunnel::ParameterError::CustomTunnelHostResolution;
    case From::NETWORK_IPV4_UNAVAILABLE:
        return tunnel::ParameterError::Ipv4Unavailable;
    case From::NETWORK_IPV6_UNAVAILABLE:
        return tunnel::ParameterError::Ipv6Unavailable;
    }
    return tunnel::ParameterError::Unknown;
}

// Nothing for the causes that only Android has.
std::optional<tunnel::ErrorCause> readCause(rpc::ErrorState::Cause cause) {
    using enum tunnel::ErrorCause;
    using From = rpc::ErrorState::Cause;
    switch (cause) {
    case From::AUTH_FAILED:
        return AuthFailed;
    case From::IPV6_UNAVAILABLE:
        return Ipv6Unavailable;
    case From::SET_FIREWALL_POLICY_ERROR:
        return SetFirewallPolicyError;
    case From::SET_DNS_ERROR:
        return SetDnsError;
    case From::START_TUNNEL_ERROR:
        return StartTunnelError;
    case From::CREATE_TUNNEL_DEVICE:
        return CreateTunnelDeviceError;
    case From::TUNNEL_PARAMETER_ERROR:
        return TunnelParameterError;
    case From::IS_OFFLINE:
        return IsOffline;
    case From::SPLIT_TUNNEL_ERROR:
        return SplitTunnelError;
    case From::NEED_FULL_DISK_PERMISSIONS:
        return NeedFullDiskPermissions;
    case From::NOT_PREPARED:
    case From::OTHER_ALWAYS_ON_APP:
    case From::OTHER_LEGACY_ALWAYS_ON_VPN:
    case From::INVALID_DNS_SERVERS:
    case From::INVALID_IPV6_CONFIG:
        return {};
    }
    return Unknown;
}

std::optional<tunnel::ErrorDetails> readError(const rpc::ErrorState &from) {
    const auto cause = readCause(from.cause());
    if (!cause)
        return {};
    tunnel::ErrorDetails error{.cause = *cause};
    if (from.hasBlockingError())
        error.blockingError = readFirewallError(from.blockingError());
    if (error.cause == tunnel::ErrorCause::AuthFailed)
        error.authFailure = readAuthFailure(from.authFailedError());
    if (error.cause == tunnel::ErrorCause::TunnelParameterError)
        error.parameterError = readParameterError(from.parameterError());
    if (error.cause == tunnel::ErrorCause::SetFirewallPolicyError)
        error.policyError = readFirewallError(
            valueOf(from, &rpc::ErrorState::hasPolicyError, &rpc::ErrorState::policyError));
    if (error.cause == tunnel::ErrorCause::CreateTunnelDeviceError && from.hasCreateTunnelError())
        error.osError = from.createTunnelError();
    return error;
}

tunnel::AfterDisconnect readAfterDisconnect(rpc::AfterDisconnect after) {
    switch (after) {
    case rpc::AfterDisconnect::NOTHING:
        return tunnel::AfterDisconnect::Nothing;
    case rpc::AfterDisconnect::BLOCK:
        return tunnel::AfterDisconnect::Block;
    case rpc::AfterDisconnect::RECONNECT:
        return tunnel::AfterDisconnect::Reconnect;
    }
    return tunnel::AfterDisconnect::Unknown;
}

} // namespace

tunnel::Protocol readProtocol(rpc::TransportProtocol protocol) {
    switch (protocol) {
    case rpc::TransportProtocol::UDP:
        return tunnel::Protocol::Udp;
    case rpc::TransportProtocol::TCP:
        return tunnel::Protocol::Tcp;
    }
    return tunnel::Protocol::Unknown;
}

rpc::TransportProtocol writeProtocol(tunnel::Protocol protocol) {
    return protocol == tunnel::Protocol::Tcp ? rpc::TransportProtocol::TCP
                                             : rpc::TransportProtocol::UDP;
}

std::optional<tunnel::State> readTunnelState(const rpc::TunnelState &from) {
    tunnel::State state;
    if (from.hasDisconnected()) {
        const auto &disconnected = from.disconnected();
        state.phase = tunnel::Phase::Disconnected;
        state.lockedDown = disconnected.lockedDown();
        if (disconnected.hasDisconnectedLocation())
            state.location = readLocation(disconnected.disconnectedLocation());
    } else if (from.hasConnecting()) {
        state.phase = tunnel::Phase::Connecting;
        state.relay =
            readRelay(valueOf(from.connecting(), &rpc::TunnelState::Connecting::hasRelayInfo,
                              &rpc::TunnelState::Connecting::relayInfo));
        state.features = readFeatures(valueOf(from.connecting(),
                                              &rpc::TunnelState::Connecting::hasFeatureIndicators,
                                              &rpc::TunnelState::Connecting::featureIndicators));
    } else if (from.hasConnected()) {
        state.phase = tunnel::Phase::Connected;
        state.relay =
            readRelay(valueOf(from.connected(), &rpc::TunnelState::Connected::hasRelayInfo,
                              &rpc::TunnelState::Connected::relayInfo));
        state.features = readFeatures(valueOf(from.connected(),
                                              &rpc::TunnelState::Connected::hasFeatureIndicators,
                                              &rpc::TunnelState::Connected::featureIndicators));
        if (!state.relay)
            return {};
    } else if (from.hasDisconnecting()) {
        state.phase = tunnel::Phase::Disconnecting;
        state.afterDisconnect = readAfterDisconnect(from.disconnecting().afterDisconnect());
    } else if (from.hasError() && from.error().hasErrorState()) {
        const auto error = readError(from.error().errorState());
        if (!error)
            return {};
        state.phase = tunnel::Phase::Error;
        state.error = *error;
    } else {
        return {};
    }
    return state;
}

} // namespace krtek::service
