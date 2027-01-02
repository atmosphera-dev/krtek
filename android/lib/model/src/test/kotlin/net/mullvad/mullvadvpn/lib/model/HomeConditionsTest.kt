package net.mullvad.mullvadvpn.lib.model

import java.util.UUID
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import org.junit.jupiter.api.Test

class HomeConditionsTest {
    private val names =
        HomeConditions(
            enabled = true,
            groups =
                listOf(
                    HomeConditionGroup(
                        GroupNetwork.Wifi(checkNotNull(SsidIdentity.fromUserText("Home")))
                    )
                ),
        )
    private val ranges =
        HomeConditions(
            enabled = true,
            groups = listOf(HomeConditionGroup(GroupNetwork.Any, "10.4.0.0/16")),
        )

    private fun home(enabled: Boolean, conditions: HomeConditions) =
        LocalNetworkAccess(
            homeTunnels =
                listOf(
                    HomeTunnel(
                        id = UUID(0, 1),
                        enabled = enabled,
                        routedPrefixes = emptyList(),
                        peer =
                            HomeTunnel.Peer(emptyList(), "home.example", 51820, emptyList(), null),
                        network = HomeTunnel.Network(emptyList(), null, emptyList()),
                        secretRef = UUID(0, 2),
                        conditions = conditions,
                    )
                )
        )

    @Test
    fun `should report wifi names when a tunnel using them is turned on added or edited`() {
        assertTrue(turnsOnWifiNames(home(false, names), home(true, names)))
        assertTrue(turnsOnWifiNames(LocalNetworkAccess(), home(false, names)))
        assertTrue(turnsOnWifiNames(home(false, ranges), home(false, names)))
    }

    @Test
    fun `should not report wifi names for ranges turning off or unrelated changes`() {
        assertFalse(turnsOnWifiNames(home(false, ranges), home(true, ranges)))
        assertFalse(turnsOnWifiNames(home(true, names), home(false, names)))
        assertFalse(turnsOnWifiNames(home(true, names), LocalNetworkAccess()))
        val before = home(true, names)
        assertFalse(turnsOnWifiNames(before, before.copy(enabled = true)))
    }
}
