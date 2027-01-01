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
        ?.let {
            ModelHomeTunnelStatus(revision.toULong(), it, observed)
        }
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
            homeSsidFromHex(reason.value)?.let { HomePauseReason.MatchingSsid(it) }
        is HomeConditionPause.Reason.MatchingCidr -> reason.value.toMatchingCidr()
        is HomeConditionPause.Reason.MatchingGroup -> reason.value.toReasonOfGroup()
        is HomeConditionPause.Reason.NoMatch -> HomePauseReason.NoMatch
        is HomeConditionPause.Reason.Unknown -> HomePauseReason.Unknown
        null -> null
    }

/** This app has no groups, so it names the part that says most. */
private fun HomeConditionGroup.toReasonOfGroup(): HomePauseReason? {
    val range = cidr
    val name = ssid_hex
    return when {
        name != null -> homeSsidFromHex(name)?.let { HomePauseReason.MatchingSsid(it) }
        range != null -> range.toMatchingCidr()
        else -> HomePauseReason.MatchingKind
    }
}

private fun String.toMatchingCidr(): HomePauseReason? =
    takeIf { normalizeIpv4Cidr(it) == it }?.let { HomePauseReason.MatchingCidr(it) }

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
