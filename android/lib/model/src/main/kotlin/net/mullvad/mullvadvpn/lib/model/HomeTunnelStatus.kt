package net.mullvad.mullvadvpn.lib.model

import java.time.Instant

data class HomeTunnelStatus(val revision: ULong, val state: HomeTunnelState)

sealed interface HomeTunnelState {
    data object Inactive : HomeTunnelState

    data object Connecting : HomeTunnelState

    data class Connected(val lastHandshake: Instant) : HomeTunnelState

    data object CredentialsUnavailable : HomeTunnelState

    data object CarrierFailed : HomeTunnelState

    data object WaitingForMullvad : HomeTunnelState
}
