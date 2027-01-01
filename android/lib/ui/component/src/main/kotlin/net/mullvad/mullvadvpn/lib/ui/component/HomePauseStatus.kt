package net.mullvad.mullvadvpn.lib.ui.component

import android.content.res.Resources
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalResources
import net.mullvad.mullvadvpn.lib.model.GroupNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionGroup
import net.mullvad.mullvadvpn.lib.model.HomeConditionNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionTransport
import net.mullvad.mullvadvpn.lib.model.HomePauseReason
import net.mullvad.mullvadvpn.lib.ui.resource.R

@Composable
fun homePauseStatus(reason: HomePauseReason, network: HomeConditionNetwork?): String =
    LocalResources.current.homePauseStatus(reason, network)

internal fun Resources.homePauseStatus(
    reason: HomePauseReason,
    network: HomeConditionNetwork?,
): String {
    val label =
        when (reason) {
            is HomePauseReason.MatchingGroup -> homeConditionGroup(reason.group)
            HomePauseReason.NoMatch,
            HomePauseReason.Unknown ->
                network?.ssid?.displayText()
                    ?: getString(
                        if (network?.transport == HomeConditionTransport.Cellular)
                            R.string.home_tunnel_cellular
                        else R.string.home_tunnel_this_network
                    )
        }
    return getString(R.string.home_tunnel_paused_on, label)
}

/** Everything that has to match, like "Ethernet, 10.4.0.0/16". */
private fun Resources.homeConditionGroup(group: HomeConditionGroup): String {
    val network =
        when (val network = group.network) {
            GroupNetwork.Any -> null
            GroupNetwork.AnyWifi -> getString(R.string.home_conditions_network_wifi)
            is GroupNetwork.Wifi -> network.ssid.displayText()
            GroupNetwork.Ethernet -> getString(R.string.home_conditions_network_ethernet)
        }
    return listOfNotNull(network, group.cidr).joinToString()
}
