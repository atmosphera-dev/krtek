package net.mullvad.mullvadvpn.lib.model

import java.util.UUID

/** The public policy record, also part of the exact whole-policy comparison token. */
data class HomeTunnel(
    val id: UUID,
    val enabled: Boolean,
    val routedPrefixes: List<String>,
    val peer: Peer,
    val network: Network,
    val secretRef: UUID,
    val routeThroughMullvad: Boolean = false,
    val conditions: HomeConditions = HomeConditions(),
    val amnezia: Amnezia? = null,
) {
    data class Peer(
        val allowedIps: List<String>,
        val endpointHost: String,
        val endpointPort: Int,
        val publicKey: List<Byte>,
        val persistentKeepalive: Int?,
    ) {
        override fun toString() = "HomeTunnel.Peer(redacted)"
    }

    data class Network(val addresses: List<String>, val mtu: Int?, val dnsServers: List<String>) {
        override fun toString() = "HomeTunnel.Network(redacted)"
    }

    /** AmneziaWG settings, or null for plain WireGuard. Only returned to the daemon unchanged. */
    data class Amnezia(val parameters: String, val headerProtection: Boolean) {
        override fun toString() = "HomeTunnel.Amnezia(redacted)"
    }

    override fun toString() = "HomeTunnel(enabled=$enabled)"
}

/**
 * Whether the name of a Wi-Fi network matters now. Conditions that pause the tunnel say where home
 * is, also while it is off. The others only decide about a tunnel that is on.
 */
val HomeTunnel.usesWifiNames: Boolean
    get() =
        conditions.usesWifiNames && (enabled || conditions.mode == HomeConditionMode.PauseOnMatch)

/** Presence selects the tunnel path even when a disabled draft has no profile ID. */
data class HomeTunnelDnsAssociation(val profileId: UUID?)
