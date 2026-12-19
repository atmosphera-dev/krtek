package net.mullvad.mullvadvpn.lib.model

import java.net.Inet6Address
import java.net.InetAddress

/** Numeric-only and family-preserving. No hostname lookup or mapped-v6 collapse. */
class HomeDnsResolver
private constructor(
    val numericAddress: String,
    private val octets: ByteArray,
) {
    fun addressBytes(): ByteArray = octets.copyOf()

    /** Peer AllowedIPs grant DNS reachability independently of app-routed prefixes. */
    fun isUsableThrough(allowedIps: List<String>, addresses: List<String>): Boolean {
        val ip =
            if (':' in numericAddress) Inet6Address.getByAddress(null, octets, 0)
            else InetAddress.getByAddress(octets)
        val assigned = addresses.mapNotNull { parse(it.substringBefore('/')) }
        return isUsableAddress(ip) &&
            this !in assigned &&
            assigned.any { it.octets.size == octets.size } &&
            allowedIps.any { LocalCidr.parseNetwork(it).getOrNull()?.contains(octets) == true }
    }

    private fun isUsableAddress(ip: InetAddress): Boolean =
        !ip.isAnyLocalAddress &&
            !ip.isLoopbackAddress &&
            !ip.isMulticastAddress &&
            numericAddress != "255.255.255.255"

    override fun equals(other: Any?): Boolean =
        other is HomeDnsResolver && octets.contentEquals(other.octets)

    override fun hashCode(): Int = octets.contentHashCode()

    override fun toString(): String = "HomeDnsResolver(redacted)"

    companion object {
        fun parse(text: String): HomeDnsResolver? =
            LocalCidr.parseAddress(text)?.let { HomeDnsResolver(LocalCidr.formatAddress(it), it) }
    }
}
