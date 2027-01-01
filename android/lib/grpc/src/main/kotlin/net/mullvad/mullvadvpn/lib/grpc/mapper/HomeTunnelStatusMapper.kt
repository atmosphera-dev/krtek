package net.mullvad.mullvadvpn.lib.grpc.mapper

import java.time.Instant
import mullvad_daemon.management_interface.HomeConditionGroup
import mullvad_daemon.management_interface.HomeConditionNetwork as WireNetwork
import mullvad_daemon.management_interface.HomeConditionPause
import mullvad_daemon.management_interface.HomeTunnelStatus
import net.mullvad.mullvadvpn.lib.model.HomeConditionNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionTransport
import net.mullvad.mullvadvpn.lib.model.HomePauseReason
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.HomeTunnelStatus as ModelHomeTunnelStatus
import net.mullvad.mullvadvpn.lib.model.normalizeIpv4Cidr

internal fun HomeTunnelStatus.toDomainOrNull(): ModelHomeTunnelStatus? {
    val sample = state?.toTunnelState()
    val observed = network?.let { it.toDomainOrNull() ?: return null }
    return sample
        ?.takeIf { revision != 0L }
        ?.let { ModelHomeTunnelStatus(revision.toULong(), it, observed) }
}

private fun HomeTunnelStatus.State.toTunnelState(): HomeTunnelState? =
    when (this) {
        is HomeTunnelStatus.State.Inactive -> HomeTunnelState.Inactive
        is HomeTunnelStatus.State.Connecting -> HomeTunnelState.Connecting
        is HomeTunnelStatus.State.LastHandshakeUnixSeconds ->
            value
                .takeIf { it in 1..Instant.MAX.epochSecond }
                ?.let { HomeTunnelState.Connected(Instant.ofEpochSecond(it)) }
        is HomeTunnelStatus.State.Error -> value.toFailureState()
        is HomeTunnelStatus.State.WaitingForNetwork -> HomeTunnelState.WaitingForNetwork
        is HomeTunnelStatus.State.PausedByCondition ->
            value.toPauseReason()?.let { HomeTunnelState.PausedByCondition(it) }
    }

private fun HomeTunnelStatus.Error.toFailureState(): HomeTunnelState? =
    when (this) {
        HomeTunnelStatus.Error.CREDENTIALS_UNAVAILABLE -> HomeTunnelState.CredentialsUnavailable
        HomeTunnelStatus.Error.CARRIER_FAILED -> HomeTunnelState.CarrierFailed
        HomeTunnelStatus.Error.WAITING_FOR_MULLVAD -> HomeTunnelState.WaitingForMullvad
        HomeTunnelStatus.Error.UNSPECIFIED -> null
    }

private fun HomeConditionPause.toPauseReason(): HomePauseReason? =
    when (val reason = reason) {
        is HomeConditionPause.Reason.MatchingSsidHex ->
            HomeConditionGroup(HomeConditionGroup.Network.WIFI, ssid_hex = reason.value)
                .toMatchingGroup()
        is HomeConditionPause.Reason.MatchingCidr ->
            HomeConditionGroup(HomeConditionGroup.Network.ANY, cidr = reason.value)
                .toMatchingGroup()
        is HomeConditionPause.Reason.MatchingGroup -> reason.value.toMatchingGroup()
        is HomeConditionPause.Reason.NoMatch -> HomePauseReason.NoMatch
        is HomeConditionPause.Reason.Unknown -> HomePauseReason.Unknown
        null -> null
    }

/** The two older ways to name a group say the same as this one. */
private fun HomeConditionGroup.toMatchingGroup(): HomePauseReason? {
    val hasCanonicalRange = cidr?.let { normalizeIpv4Cidr(it) == it } != false
    val group = toDomainOrNull()?.takeIf { hasCanonicalRange }
    return group?.let { HomePauseReason.MatchingGroup(it) }
}

private fun WireNetwork.toDomainOrNull(): HomeConditionNetwork? {
    val transport =
        when (transport) {
            WireNetwork.Transport.WIFI -> HomeConditionTransport.Wifi
            WireNetwork.Transport.ETHERNET -> HomeConditionTransport.Ethernet
            WireNetwork.Transport.CELLULAR -> HomeConditionTransport.Cellular
            WireNetwork.Transport.OTHER -> HomeConditionTransport.Other
        }
    val ssid = ssid_hex?.let(::homeSsidFromHex)
    return if (
        (ssid_hex == null || ssid != null) && addresses.all { normalizeIpv4Cidr(it) != null }
    ) {
        HomeConditionNetwork(transport, ssid, addresses)
    } else null
}
