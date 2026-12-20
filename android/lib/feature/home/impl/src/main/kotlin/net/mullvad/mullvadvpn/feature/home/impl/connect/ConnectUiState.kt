package net.mullvad.mullvadvpn.feature.home.impl.connect

import net.mullvad.mullvadvpn.lib.model.ConnectionPath
import net.mullvad.mullvadvpn.lib.model.GeoIpLocation
import net.mullvad.mullvadvpn.lib.model.HomeConditionNetwork
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.InAppNotification
import net.mullvad.mullvadvpn.lib.model.LatLong
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.TunnelState

data class ConnectUiState(
    val internetLocation: GeoIpLocation?,
    val selectedRelayItemTitle: String?,
    val tunnelState: TunnelState,
    val hops: ConnectionPath,
    val locations: List<LatLong>,
    val inAppNotification: InAppNotification?,
    val deviceName: String?,
    val daysLeftUntilExpiry: Long?,
    val isPlayBuild: Boolean,
    val showMigrationGuideNotificationDot: Boolean,
    val wireGuard: MainWireGuardState = MainWireGuardState(),
) {

    val showLoading =
        tunnelState is TunnelState.Connecting || tunnelState is TunnelState.Disconnecting

    companion object {
        val INITIAL =
            ConnectUiState(
                internetLocation = null,
                selectedRelayItemTitle = null,
                tunnelState = TunnelState.Disconnected(),
                hops = ConnectionPath(),
                locations = emptyList(),
                inAppNotification = null,
                deviceName = null,
                daysLeftUntilExpiry = null,
                isPlayBuild = false,
                showMigrationGuideNotificationDot = false,
            )
    }
}

data class MainWireGuardState(
    val policy: LocalNetworkAccess? = null,
    val carrier: HomeTunnelState? = null,
    val saving: Boolean = false,
    val lockdown: Boolean? = null,
    val network: HomeConditionNetwork? = null,
)
