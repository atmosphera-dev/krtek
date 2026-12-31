package net.mullvad.mullvadvpn.lib.ui.component

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import net.mullvad.mullvadvpn.lib.model.HomeConditionNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionTransport
import net.mullvad.mullvadvpn.lib.model.HomePauseReason
import net.mullvad.mullvadvpn.lib.ui.resource.R

@Composable
fun homePauseStatus(reason: HomePauseReason, network: HomeConditionNetwork?): String {
    val label =
        when (reason) {
            is HomePauseReason.MatchingSsid -> reason.ssid.displayText()
            is HomePauseReason.MatchingCidr -> reason.cidr
            HomePauseReason.MatchingKind,
            HomePauseReason.NoMatch,
            HomePauseReason.Unknown ->
                network?.ssid?.displayText()
                    ?: stringResource(
                        if (network?.transport == HomeConditionTransport.Cellular)
                            R.string.home_tunnel_cellular
                        else R.string.home_tunnel_this_network
                    )
        }
    return stringResource(R.string.home_tunnel_paused_on, label)
}
