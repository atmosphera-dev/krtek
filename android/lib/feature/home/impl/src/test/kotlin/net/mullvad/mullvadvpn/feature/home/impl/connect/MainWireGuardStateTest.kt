package net.mullvad.mullvadvpn.feature.home.impl.connect

import java.util.UUID
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import net.mullvad.mullvadvpn.lib.model.GroupNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionGroup
import net.mullvad.mullvadvpn.lib.model.HomeConditionMode
import net.mullvad.mullvadvpn.lib.model.HomeConditions
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.LocationAccess
import net.mullvad.mullvadvpn.lib.model.SsidIdentity
import org.junit.jupiter.api.Test

class MainWireGuardStateTest {
    private val granted = LocationAccess(coarse = true, fine = true, background = true, true)
    private val whileInUse = granted.copy(background = false)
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

    private fun locationMissing(
        access: LocationAccess,
        enabled: Boolean = true,
        conditions: HomeConditions = names,
    ): Boolean {
        val tunnel =
            HomeTunnel(
                id = UUID(0, 1),
                enabled = enabled,
                routedPrefixes = emptyList(),
                peer = HomeTunnel.Peer(emptyList(), "home.example", 51820, emptyList(), null),
                network = HomeTunnel.Network(emptyList(), null, emptyList()),
                secretRef = UUID(0, 2),
                conditions = conditions,
            )
        return ConnectUiState.INITIAL.copy(
                wireGuard = MainWireGuardState(LocalNetworkAccess(homeTunnels = listOf(tunnel)))
            )
            .withLocationAccess(access)
            .wireGuard
            .locationMissing
    }

    @Test
    fun `should warn while an active tunnel cannot read the wifi names it compares`() {
        assertTrue(locationMissing(whileInUse))
        assertTrue(locationMissing(granted.copy(switchedOn = false)))
        assertFalse(locationMissing(granted))
    }

    @Test
    fun `should warn while a tunnel is off only if its conditions say where home is`() {
        assertTrue(locationMissing(whileInUse, enabled = false))
        assertFalse(locationMissing(granted, enabled = false))
        val connect = names.copy(mode = HomeConditionMode.ConnectOnlyOnMatch)
        assertTrue(locationMissing(whileInUse, conditions = connect))
        assertFalse(locationMissing(whileInUse, enabled = false, conditions = connect))
    }

    @Test
    fun `should not warn when nothing needs wifi names`() {
        assertFalse(locationMissing(whileInUse, conditions = HomeConditions()))
        assertFalse(ConnectUiState.INITIAL.withLocationAccess(whileInUse).wireGuard.locationMissing)
    }
}
