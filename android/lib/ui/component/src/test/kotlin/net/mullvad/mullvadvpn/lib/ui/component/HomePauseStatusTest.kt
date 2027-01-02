package net.mullvad.mullvadvpn.lib.ui.component

import android.content.res.Resources
import io.mockk.every
import io.mockk.mockk
import kotlin.test.assertEquals
import net.mullvad.mullvadvpn.lib.model.GroupNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionGroup
import net.mullvad.mullvadvpn.lib.model.HomeConditionNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionTransport
import net.mullvad.mullvadvpn.lib.model.HomePauseReason
import net.mullvad.mullvadvpn.lib.model.SsidIdentity
import net.mullvad.mullvadvpn.lib.ui.resource.R
import org.junit.jupiter.api.Test

class HomePauseStatusTest {
    private val resources =
        mockk<Resources> {
            every { getString(R.string.home_conditions_network_wifi) } returns "Wi-Fi"
            every { getString(R.string.home_conditions_network_ethernet) } returns "Ethernet"
            every { getString(R.string.home_tunnel_cellular) } returns "cellular"
            every { getString(R.string.home_tunnel_this_network) } returns "this network"
            every { getString(R.string.home_tunnel_paused_on, any()) } answers
                {
                    "Paused on ${secondArg<Array<*>>().single()}"
                }
        }
    private val home = checkNotNull(SsidIdentity.fromUserText("Home"))
    private val range = "10.4.0.0/16"

    @Test
    fun `should name every part of the group that pauses the tunnel`() {
        fun pausedOn(network: GroupNetwork, cidr: String? = null) =
            resources.homePauseStatus(
                HomePauseReason.MatchingGroup(HomeConditionGroup(network, cidr)),
                network = null,
            )
        assertEquals("Paused on Home", pausedOn(GroupNetwork.Wifi(home)))
        assertEquals("Paused on 10.4.0.0/16", pausedOn(GroupNetwork.Any, range))
        assertEquals("Paused on Home, 10.4.0.0/16", pausedOn(GroupNetwork.Wifi(home), range))
        assertEquals("Paused on Wi-Fi", pausedOn(GroupNetwork.AnyWifi))
        assertEquals("Paused on Ethernet, 10.4.0.0/16", pausedOn(GroupNetwork.Ethernet, range))
    }

    @Test
    fun `should name the network when no group says why`() {
        fun pausedOn(network: HomeConditionNetwork?) =
            resources.homePauseStatus(HomePauseReason.NoMatch, network)
        val wifi = HomeConditionNetwork(HomeConditionTransport.Wifi, home, emptyList())
        assertEquals("Paused on Home", pausedOn(wifi))
        assertEquals("Paused on this network", pausedOn(wifi.copy(ssid = null)))
        assertEquals(
            "Paused on cellular",
            pausedOn(HomeConditionNetwork(HomeConditionTransport.Cellular, null, emptyList())),
        )
        assertEquals("Paused on this network", pausedOn(null))
    }
}
