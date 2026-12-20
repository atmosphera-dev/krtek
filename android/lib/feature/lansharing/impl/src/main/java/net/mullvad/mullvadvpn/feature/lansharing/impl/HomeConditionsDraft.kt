package net.mullvad.mullvadvpn.feature.lansharing.impl

import net.mullvad.mullvadvpn.lib.model.HomeConditionMode
import net.mullvad.mullvadvpn.lib.model.HomeConditionNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionTransport
import net.mullvad.mullvadvpn.lib.model.HomeConditions
import net.mullvad.mullvadvpn.lib.model.LocalCidr
import net.mullvad.mullvadvpn.lib.model.SsidIdentity
import net.mullvad.mullvadvpn.lib.model.normalizeIpv4Cidr

data class HomeConditionsDraft(
    val conditions: HomeConditions,
    val ssidText: String = "",
    val cidrText: String = "",
    val ssidError: Int? = null,
    val cidrError: Int? = null,
) {
    val hasPendingInput: Boolean
        get() = ssidText.isNotEmpty() || cidrText.isNotEmpty()

    val saveProblem: Int?
        get() =
            when {
                hasPendingInput -> R.string.home_conditions_pending_input
                conditions.enabled && conditions.ssids.isEmpty() && conditions.cidrs.isEmpty() ->
                    R.string.home_conditions_add_condition
                else -> null
            }

    fun addSsid(ssid: SsidIdentity? = SsidIdentity.fromUserText(ssidText)): HomeConditionsDraft =
        when {
            ssid == null -> copy(ssidError = R.string.home_conditions_invalid_ssid)
            ssid in conditions.ssids -> copy(ssidError = R.string.home_conditions_duplicate)
            else ->
                copy(
                    conditions = conditions.copy(ssids = conditions.ssids + ssid),
                    ssidText = "",
                    ssidError = null,
                )
        }

    fun addCidr(input: String = cidrText): HomeConditionsDraft {
        val cidr = normalizeIpv4Cidr(input)
        return when {
            cidr == null -> copy(cidrError = R.string.home_conditions_invalid_cidr)
            cidr in conditions.cidrs -> copy(cidrError = R.string.home_conditions_duplicate)
            else ->
                copy(
                    conditions = conditions.copy(cidrs = conditions.cidrs + cidr),
                    cidrText = "",
                    cidrError = null,
                )
        }
    }

    override fun toString(): String = "HomeConditionsDraft(redacted)"
}

internal enum class HomeDraftMatch {
    Match,
    NoMatch,
    Unknown,
    WaitingForNetwork,
}

internal data class HomeDraftPreview(val match: HomeDraftMatch, val requestsConnection: Boolean)

internal fun evaluateDraftPreview(
    draft: HomeConditionsDraft,
    network: HomeConditionNetwork?,
): HomeDraftPreview {
    val conditions = draft.conditions
    val match =
        when {
            network == null -> HomeDraftMatch.WaitingForNetwork
            network.ssid != null && network.ssid in conditions.ssids -> HomeDraftMatch.Match
            matchesHomeCidr(network, conditions) -> HomeDraftMatch.Match
            network.transport == HomeConditionTransport.Wifi &&
                network.ssid == null &&
                conditions.ssids.isNotEmpty() -> HomeDraftMatch.Unknown
            else -> HomeDraftMatch.NoMatch
        }
    val requestsConnection =
        match != HomeDraftMatch.WaitingForNetwork &&
            when (conditions.mode) {
                HomeConditionMode.PauseOnMatch -> match != HomeDraftMatch.Match
                HomeConditionMode.ConnectOnlyOnMatch -> match == HomeDraftMatch.Match
            }
    return HomeDraftPreview(match, requestsConnection)
}

private fun matchesHomeCidr(network: HomeConditionNetwork, conditions: HomeConditions): Boolean {
    if (
        network.transport != HomeConditionTransport.Wifi &&
            network.transport != HomeConditionTransport.Ethernet
    )
        return false
    val hosts = network.addresses.mapNotNull { LocalCidr.parseAddress(it.substringBefore('/')) }
    return conditions.cidrs.any { text ->
        LocalCidr.parseNetwork(text).getOrNull()?.let { cidr -> hosts.any(cidr::contains) } == true
    }
}

internal fun currentWifiSubnet(network: HomeConditionNetwork?): String? =
    network
        ?.takeIf { it.transport == HomeConditionTransport.Wifi }
        ?.addresses
        ?.firstNotNullOfOrNull(::normalizeIpv4Cidr)
