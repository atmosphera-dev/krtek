package net.mullvad.mullvadvpn.feature.lansharing.impl

import net.mullvad.mullvadvpn.lib.model.PrepareError

sealed interface LocalNetworkSharingSideEffect {
    data class RequestLocalAccess(val needsWifi: Boolean) : LocalNetworkSharingSideEffect

    data class NotPrepared(val error: PrepareError) : LocalNetworkSharingSideEffect

    data object PermissionDenied : LocalNetworkSharingSideEffect
}
