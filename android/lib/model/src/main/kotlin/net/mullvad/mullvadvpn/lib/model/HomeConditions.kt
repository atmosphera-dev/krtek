package net.mullvad.mullvadvpn.lib.model

enum class HomeConditionMode {
    PauseOnMatch,
    ConnectOnlyOnMatch,
}

/**
 * One group is enough. [ssids] and [cidrs] are the closest old form of the groups, which the daemon
 * works out. They are only kept to return them as they were read: without groups, an unchanged old
 * form tells the daemon to keep the saved groups.
 */
data class HomeConditions(
    val enabled: Boolean = false,
    val mode: HomeConditionMode = HomeConditionMode.PauseOnMatch,
    val groups: List<HomeConditionGroup> = emptyList(),
    val ssids: List<SsidIdentity> = emptyList(),
    val cidrs: List<String> = emptyList(),
) {
    /** Address ranges need no location access; Wi-Fi names do. */
    val usesWifiNames: Boolean
        get() = enabled && ssids.isNotEmpty()

    override fun toString(): String = "HomeConditions(enabled=$enabled, mode=$mode)"
}

/** All parts have to match. */
data class HomeConditionGroup(val network: GroupNetwork, val cidr: String? = null) {
    override fun toString(): String = "HomeConditionGroup(redacted)"
}

sealed interface GroupNetwork {
    /** Says nothing without a range. */
    data object Any : GroupNetwork

    data object AnyWifi : GroupNetwork

    data class Wifi(val ssid: SsidIdentity) : GroupNetwork

    data object Ethernet : GroupNetwork
}

enum class HomeConditionTransport {
    Wifi,
    Ethernet,
    Cellular,
    Other,
}

data class HomeConditionNetwork(
    val transport: HomeConditionTransport,
    val ssid: SsidIdentity?,
    val addresses: List<String>,
) {
    override fun toString(): String = "HomeConditionNetwork(transport=$transport)"
}

sealed interface HomePauseReason {
    data class MatchingSsid(val ssid: SsidIdentity) : HomePauseReason

    data class MatchingCidr(val cidr: String) : HomePauseReason {
        override fun toString(): String = "MatchingCidr(redacted)"
    }

    /** Any Wi-Fi network, or Ethernet. */
    data object MatchingKind : HomePauseReason

    data object NoMatch : HomePauseReason

    data object Unknown : HomePauseReason
}

/** Whether a change turned on a tunnel that compares Wi-Fi names, or edited its conditions. */
fun turnsOnWifiNames(before: LocalNetworkAccess, after: LocalNetworkAccess): Boolean {
    val old = before.homeTunnels.singleOrNull()
    val new = after.homeTunnels.singleOrNull() ?: return false
    val turnedOn = new.enabled && old?.enabled != true
    return new.conditions.usesWifiNames && (turnedOn || new.conditions != old?.conditions)
}

/** Accept host bits and report the canonical network. IPv6 is not a Home condition. */
fun normalizeIpv4Cidr(input: String): String? {
    val text = input.trim()
    if (':' in text) return null
    return LocalCidr.parseNetwork(text)
        .fold(
            { (it as? LocalCidrError.Noncanonical)?.suggested },
            LocalCidr::toString,
        )
}
