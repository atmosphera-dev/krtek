package net.mullvad.mullvadvpn.lib.model

enum class ToolRouteKind {
    UNKNOWN,
    WIREGUARD,
    LOCAL,
    MULLVAD,
    DIRECT,
    BLOCKED,
    MULLVAD_DNS,
    SYSTEM_DNS,
}

enum class ToolBlockReason {
    UNSPECIFIED,
    KILL_SWITCH,
    WAITING_FOR_MULLVAD,
    WIREGUARD_OFF,
    WIREGUARD_UNAVAILABLE,
    LOCAL_ICMP_UNSUPPORTED,
    MULLVAD_CONNECTING,
    MULLVAD_BLOCKED,
    SPLIT_DNS_UNAVAILABLE,
    PRIVATE_DNS,
    NOT_IN_ALLOWED_IPS,
}

data class ToolRoute(
    val kind: ToolRouteKind = ToolRouteKind.UNKNOWN,
    val blockReason: ToolBlockReason = ToolBlockReason.UNSPECIFIED,
    val range: String? = null,
    val rule: String? = null,
    val suffix: String? = null,
    val relay: String? = null,
    val interfaceName: String? = null,
    val wifiName: String? = null,
    val transport: String? = null,
    val captureEpoch: Long = 0,
    val networkHandle: Long = 0,
) {
    override fun toString() = "ToolRoute(kind=$kind)"
}

enum class DnsCheckOutcome {
    UNAVAILABLE,
    RESPONSE,
    TIMEOUT,
    BLOCKED,
}

data class DnsCheckAnswer(
    val ipv6: Boolean,
    val outcome: DnsCheckOutcome,
    val responseCode: Int?,
    val addresses: List<String>,
    val latencyMs: Long,
    val server: String?,
    val route: ToolRoute,
) {
    override fun toString() = "DnsCheckAnswer(ipv6=$ipv6, outcome=$outcome)"
}
