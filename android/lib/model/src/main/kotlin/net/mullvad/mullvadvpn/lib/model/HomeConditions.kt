package net.mullvad.mullvadvpn.lib.model

enum class HomeConditionMode {
    PauseOnMatch,
    ConnectOnlyOnMatch,
}

data class HomeConditions(
    val enabled: Boolean = false,
    val mode: HomeConditionMode = HomeConditionMode.PauseOnMatch,
    val ssids: List<SsidIdentity> = emptyList(),
    val cidrs: List<String> = emptyList(),
) {
    /** Address ranges need no location access; Wi-Fi names do. */
    val usesWifiNames: Boolean
        get() = enabled && ssids.isNotEmpty()

    override fun toString(): String = "HomeConditions(enabled=$enabled, mode=$mode)"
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

    data object NoMatch : HomePauseReason

    data object Unknown : HomePauseReason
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
