package net.mullvad.mullvadvpn.feature.lansharing.impl

import net.mullvad.mullvadvpn.lib.model.PrepareError

sealed interface LocalNetworkSharingSideEffect {
    data class RequestLocalAccess(val needsWifi: Boolean) : LocalNetworkSharingSideEffect

    /** Auto-switch reads Wi-Fi names but does not itself reach local devices. */
    data object RequestWifiNames : LocalNetworkSharingSideEffect

    data class NotPrepared(val error: PrepareError) : LocalNetworkSharingSideEffect

    data object PermissionDenied : LocalNetworkSharingSideEffect
}
