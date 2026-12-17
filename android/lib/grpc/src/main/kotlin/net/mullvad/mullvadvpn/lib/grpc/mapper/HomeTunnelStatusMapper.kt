package net.mullvad.mullvadvpn.lib.grpc.mapper

import java.time.Instant
import mullvad_daemon.management_interface.HomeTunnelStatus
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.HomeTunnelStatus as ModelHomeTunnelStatus

internal fun HomeTunnelStatus.toDomainOrNull(): ModelHomeTunnelStatus? {
    val sample =
        when (val value = state) {
            is HomeTunnelStatus.State.Inactive -> HomeTunnelState.Inactive
            is HomeTunnelStatus.State.Connecting -> HomeTunnelState.Connecting
            is HomeTunnelStatus.State.LastHandshakeUnixSeconds ->
                value.value
                    .takeIf { it in 1..Instant.MAX.epochSecond }
                    ?.let {
                        HomeTunnelState.Connected(Instant.ofEpochSecond(it))
                    }
            is HomeTunnelStatus.State.Error ->
                when (value.value) {
                    HomeTunnelStatus.Error.CREDENTIALS_UNAVAILABLE ->
                        HomeTunnelState.CredentialsUnavailable
                    HomeTunnelStatus.Error.CARRIER_FAILED -> HomeTunnelState.CarrierFailed
                    HomeTunnelStatus.Error.WAITING_FOR_MULLVAD -> HomeTunnelState.WaitingForMullvad
                    HomeTunnelStatus.Error.UNSPECIFIED -> null
                }
            null -> null
        }
    return sample?.takeIf { revision != 0L }?.let { ModelHomeTunnelStatus(revision.toULong(), it) }
}
