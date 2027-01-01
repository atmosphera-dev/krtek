package net.mullvad.mullvadvpn.lib.grpc.mapper

import mullvad_daemon.management_interface.HomeAmnezia as WireHomeAmnezia
import mullvad_daemon.management_interface.HomeConditionGroup as WireConditionGroup
import mullvad_daemon.management_interface.HomeConditions as WireHomeConditions
import mullvad_daemon.management_interface.HomeTunnel as WireHomeTunnel
import net.mullvad.mullvadvpn.lib.model.GroupNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionGroup
import net.mullvad.mullvadvpn.lib.model.HomeConditionMode
import net.mullvad.mullvadvpn.lib.model.HomeConditions
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.LocalCidr
import net.mullvad.mullvadvpn.lib.model.SsidIdentity
import net.mullvad.mullvadvpn.lib.model.normalizeIpv4Cidr
import okio.ByteString.Companion.toByteString

internal fun WireHomeTunnel.toDomainHomeTunnel(): HomeTunnel {
    // Reject unrepresentable input, but keep the actual prefix text (including interface host
    // bits), order and duplicates. Home ranges aren't limited to the private Local CIDRs.
    require((routed_prefixes + peer_allowed_ips + addresses).all(::isIpPrefix)) {
        "Invalid Home prefix"
    }
    require(dns_servers.all { LocalCidr.parseAddress(it) != null }) { "Invalid Home DNS address" }
    require(peer_public_key.size == WIREGUARD_PUBLIC_KEY_BYTES) { "Invalid Home public key" }
    return HomeTunnel(
        id = homeId(id),
        enabled = enabled,
        routeThroughMullvad = route_through_mullvad,
        conditions = conditions?.toDomain() ?: HomeConditions(),
        routedPrefixes = routed_prefixes,
        peer =
            HomeTunnel.Peer(
                allowedIps = peer_allowed_ips,
                endpointHost = endpoint_host,
                endpointPort = endpoint_port.narrowHomeNumber(),
                publicKey = peer_public_key.toByteArray().toList(),
                persistentKeepalive = persistent_keepalive?.narrowHomeNumber(),
            ),
        network = HomeTunnel.Network(addresses, mtu?.narrowHomeNumber(), dns_servers),
        secretRef = homeId(secret_ref),
        amnezia = amnezia?.let { HomeTunnel.Amnezia(it.parameters, it.header_protection) },
    )
}

internal fun HomeTunnel.toWireHomeTunnel(): WireHomeTunnel =
    WireHomeTunnel(
        id = id.toString(),
        enabled = enabled,
        route_through_mullvad = routeThroughMullvad,
        conditions = conditions.takeIf { it != HomeConditions() }?.toWire(),
        routed_prefixes = routedPrefixes,
        peer_allowed_ips = peer.allowedIps,
        addresses = network.addresses,
        endpoint_host = peer.endpointHost,
        endpoint_port = peer.endpointPort,
        peer_public_key = peer.publicKey.toByteArray().toByteString(),
        persistent_keepalive = peer.persistentKeepalive,
        mtu = network.mtu,
        dns_servers = network.dnsServers,
        secret_ref = secretRef.toString(),
        amnezia = amnezia?.let { WireHomeAmnezia(it.parameters, it.headerProtection) },
    )

private fun WireHomeConditions.toDomain(): HomeConditions {
    require(cidrs.all { normalizeIpv4Cidr(it) != null }) { "Invalid Home condition prefix" }
    val mode =
        when (mode) {
            WireHomeConditions.Mode.PAUSE_ON_MATCH -> HomeConditionMode.PauseOnMatch
            WireHomeConditions.Mode.CONNECT_ONLY_ON_MATCH -> HomeConditionMode.ConnectOnlyOnMatch
        }
    return HomeConditions(
        enabled = enabled,
        mode = mode,
        groups =
            groups.map { requireNotNull(it.toDomainOrNull()) { "Invalid Home condition group" } },
        ssids = ssid_hex.map { requireNotNull(homeSsidFromHex(it)) { "Invalid Home Wi-Fi name" } },
        cidrs = cidrs,
    )
}

private fun HomeConditions.toWire(): WireHomeConditions =
    WireHomeConditions(
        enabled = enabled,
        mode =
            when (mode) {
                HomeConditionMode.PauseOnMatch -> WireHomeConditions.Mode.PAUSE_ON_MATCH
                HomeConditionMode.ConnectOnlyOnMatch ->
                    WireHomeConditions.Mode.CONNECT_ONLY_ON_MATCH
            },
        ssid_hex = ssids.map(SsidIdentity::encodedBytes),
        cidrs = cidrs,
        groups = groups.map(HomeConditionGroup::toWire),
    )

/** Null for a name without its network or the other way round, and for a range that is none. */
internal fun WireConditionGroup.toDomainOrNull(): HomeConditionGroup? {
    val ssid = ssid_hex?.let(::homeSsidFromHex)
    val domain =
        when (network) {
            WireConditionGroup.Network.ANY -> GroupNetwork.Any
            WireConditionGroup.Network.ANY_WIFI -> GroupNetwork.AnyWifi
            WireConditionGroup.Network.WIFI -> ssid?.let { GroupNetwork.Wifi(it) }
            WireConditionGroup.Network.ETHERNET -> GroupNetwork.Ethernet
        }
    val hasNameOnlyForWifi = (ssid_hex == null) == (domain !is GroupNetwork.Wifi)
    val hasRange = cidr?.let { normalizeIpv4Cidr(it) != null } != false
    return domain?.takeIf { hasNameOnlyForWifi && hasRange }?.let { HomeConditionGroup(it, cidr) }
}

private fun HomeConditionGroup.toWire(): WireConditionGroup =
    WireConditionGroup(
        network =
            when (network) {
                GroupNetwork.Any -> WireConditionGroup.Network.ANY
                GroupNetwork.AnyWifi -> WireConditionGroup.Network.ANY_WIFI
                is GroupNetwork.Wifi -> WireConditionGroup.Network.WIFI
                GroupNetwork.Ethernet -> WireConditionGroup.Network.ETHERNET
            },
        ssid_hex = (network as? GroupNetwork.Wifi)?.ssid?.encodedBytes(),
        cidr = cidr,
    )

internal fun homeSsidFromHex(text: String): SsidIdentity? = runCatching {
    SsidIdentity.fromBytes(text.hexToByteArray())
}
    .getOrNull()

private fun isIpPrefix(text: String): Boolean {
    val address = LocalCidr.parseAddress(text.substringBefore('/')) ?: return false
    val prefix = text.substringAfter('/', "").toIntOrNull()
    return prefix != null && prefix in 0..address.size * Byte.SIZE_BITS
}

private fun Int.narrowHomeNumber(): Int {
    require(this in 0..UShort.MAX_VALUE.toInt()) { "Invalid Home numeric field" }
    return this
}

private const val WIREGUARD_PUBLIC_KEY_BYTES = 32
