package net.mullvad.mullvadvpn.lib.grpc.mapper

import mullvad_daemon.management_interface.HomeTunnel as WireHomeTunnel
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.LocalCidr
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
    )
}

internal fun HomeTunnel.toWireHomeTunnel(): WireHomeTunnel =
    WireHomeTunnel(
        id = id.toString(),
        enabled = enabled,
        route_through_mullvad = routeThroughMullvad,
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
    )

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
