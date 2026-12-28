package net.mullvad.mullvadvpn.lib.model

import java.time.Instant

data class HomeTunnelStatus(
    val revision: ULong,
    val state: HomeTunnelState,
    val network: HomeConditionNetwork? = null,
)

/** A tunnel that has to be imported again can be turned off, but not on. */
fun HomeTunnel.canBeSwitched(state: HomeTunnelState?): Boolean =
    enabled || state != HomeTunnelState.CredentialsUnavailable

sealed interface HomeTunnelState {
    data object Inactive : HomeTunnelState

    data object Connecting : HomeTunnelState

    data class Connected(val lastHandshake: Instant) : HomeTunnelState

    data object CredentialsUnavailable : HomeTunnelState

    data object CarrierFailed : HomeTunnelState

    data object WaitingForMullvad : HomeTunnelState

    data object WaitingForNetwork : HomeTunnelState

    data class PausedByCondition(val reason: HomePauseReason) : HomeTunnelState
}
