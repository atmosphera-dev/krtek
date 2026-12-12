package net.mullvad.mullvadvpn.feature.lansharing.impl

import net.mullvad.mullvadvpn.lib.model.HomeImportPreview
import net.mullvad.mullvadvpn.lib.model.LocalCidr

private const val IPV4_BYTES = 4
private const val IPV4_SUGGESTION_PREFIX = 24
private const val IPV6_SUGGESTION_PREFIX = 64

internal fun suggestedHomeRange(addresses: List<String>): String? {
    val numeric = addresses.mapNotNull { LocalCidr.parseAddress(it.substringBefore('/')) }
    val ipv4 = numeric.firstOrNull { it.size == IPV4_BYTES }
    return if (ipv4 != null) LocalCidr.networkContaining(ipv4, IPV4_SUGGESTION_PREFIX)?.toString()
    else
        numeric
            .firstOrNull()
            ?.let { LocalCidr.networkContaining(it, IPV6_SUGGESTION_PREFIX) }
            ?.toString()
}

internal fun homeDefaultRoutes(allowedIps: List<String>): List<String> = allowedIps.filter {
    LocalCidr.parseNetwork(it).getOrNull()?.prefix == 0
}

internal fun initialHomeRanges(preview: HomeImportPreview): List<String> =
    preview.routedPrefixes.ifEmpty { listOfNotNull(suggestedHomeRange(preview.network.addresses)) }

internal enum class HomeRangeProblem(val message: Int) {
    Invalid(R.string.home_tunnel_range_invalid),
    DefaultRoute(R.string.home_tunnel_default_routes),
    Duplicate(R.string.home_tunnel_range_duplicate),
    LocalCollision(R.string.home_tunnel_range_local_collision),
}

/** Match the existing equal-prefix Local/Home rule. Nested ranges are valid. */
internal fun homeRangeProblem(ranges: List<String>, local: List<LocalCidr>): HomeRangeProblem? {
    val networks = mutableSetOf<LocalCidr>()
    return ranges.firstNotNullOfOrNull { text ->
        val range = LocalCidr.parseNetwork(text).getOrNull()
        when {
            range == null -> HomeRangeProblem.Invalid
            range.prefix == 0 -> HomeRangeProblem.DefaultRoute
            range in local -> HomeRangeProblem.LocalCollision
            !networks.add(range) -> HomeRangeProblem.Duplicate
            else -> null
        }
    }
}
