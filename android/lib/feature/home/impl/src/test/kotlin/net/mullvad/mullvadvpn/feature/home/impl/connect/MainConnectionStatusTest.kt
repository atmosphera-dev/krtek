package net.mullvad.mullvadvpn.feature.home.impl.connect

import java.time.Instant
import kotlin.test.assertEquals
import kotlin.test.assertNull
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Connected
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Connecting
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Disconnected
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.WaitingForMullvad
import net.mullvad.mullvadvpn.lib.model.ActionAfterDisconnect
import net.mullvad.mullvadvpn.lib.model.ErrorState
import net.mullvad.mullvadvpn.lib.model.ErrorStateCause
import net.mullvad.mullvadvpn.lib.model.GroupNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionGroup
import net.mullvad.mullvadvpn.lib.model.HomePauseReason
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.TunnelState
import net.mullvad.mullvadvpn.lib.ui.resource.R
import org.junit.jupiter.api.Test

class MainConnectionStatusTest {
    @Test
    fun `blocking errors should name the blocked connection in the hero and group`() {
        val blocked =
            mullvadStatus(TunnelState.Error(ErrorState(ErrorStateCause.StartTunnelError, true)))
        assertEquals(R.string.main_connection_blocked, blocked.label)
        for (wireGuard in listOf(Disconnected, Connecting, Connected)) {
            assertEquals(R.string.main_connection_blocked, statusText(blocked, wireGuard))
            assertEquals(R.string.settings_mullvad_section, connectionNames(blocked, wireGuard))
        }
        val error =
            mullvadStatus(TunnelState.Error(ErrorState(ErrorStateCause.StartTunnelError, false)))
        assertEquals(R.string.error_state, statusText(error, Disconnected))
        assertNull(connectionNames(error, Disconnected))
    }

    @Test
    fun `should prioritize connecting then connected in status text`() {
        assertEquals(R.string.disconnected, statusText(Disconnected, Disconnected))
        assertEquals(R.string.connecting, statusText(Connecting, Disconnected))
        assertEquals(R.string.connecting, statusText(Connected, Connecting))
        assertEquals(R.string.connecting, statusText(Connecting, Connected))
        assertEquals(R.string.connected, statusText(Disconnected, Connected))
        assertEquals(R.string.connected, statusText(Connected, Disconnected))
        assertEquals(R.string.connected, statusText(Connected, Connected))
    }

    @Test
    fun `should name connecting legs before connected legs`() {
        assertNull(connectionNames(Disconnected, Disconnected))
        assertEquals(R.string.settings_mullvad_section, connectionNames(Connected, Disconnected))
        assertEquals(R.string.settings_wireguard_section, connectionNames(Disconnected, Connected))
        assertEquals(R.string.main_mullvad_and_wireguard, connectionNames(Connected, Connected))
        assertEquals(R.string.settings_mullvad_section, connectionNames(Connecting, Connected))
        assertEquals(R.string.settings_wireguard_section, connectionNames(Connected, Connecting))
        assertEquals(R.string.main_mullvad_and_wireguard, connectionNames(Connecting, Connecting))
    }

    @Test
    fun `should allow cancelling reconnect and disconnecting when blocking`() {
        val reconnect = mullvadStatus(TunnelState.Disconnecting(ActionAfterDisconnect.Reconnect))
        val blocking = mullvadStatus(TunnelState.Disconnecting(ActionAfterDisconnect.Block))
        assertEquals(Connecting, reconnect)
        assertEquals(MullvadToggle(true, MullvadToggleAction.Cancel), mullvadToggle(reconnect))
        assertEquals(MullvadToggle(true, MullvadToggleAction.Disconnect), mullvadToggle(blocking))
    }

    @Test
    fun `should ignore retiring carrier status when WireGuard is disabled`() {
        val handshake = HomeTunnelState.Connected(Instant.EPOCH)
        assertEquals(Disconnected, wireGuardStatus(false, handshake))
        assertEquals(Connected, wireGuardStatus(true, handshake))
        assertEquals(Connecting, wireGuardStatus(true, HomeTunnelState.Connecting))
        assertNull(LocalNetworkAccess().withWireGuardEnabled(true))
    }

    @Test
    fun `should label waiting WireGuard without changing the hero or traffic note`() {
        val waiting = HomeTunnelState.WaitingForMullvad
        val status = wireGuardStatus(true, waiting)
        assertEquals(WaitingForMullvad, status)
        assertEquals(R.string.home_tunnel_waiting_for_mullvad, status.label)
        assertEquals(Disconnected, wireGuardStatus(false, waiting))
        assertEquals(R.string.disconnected, statusText(Disconnected, status))
        assertNull(connectionNames(Disconnected, status))
        assertNull(wireGuardTrafficNote(Disconnected, status, false))
        assertNull(wireGuardTrafficNote(Disconnected, status, true))
        assertEquals(MullvadToggle(false, null), mullvadToggle(status))
        assertEquals(
            MainConnectionStatus.Error,
            wireGuardStatus(true, HomeTunnelState.CarrierFailed),
        )
        assertEquals(
            MainConnectionStatus.Error,
            wireGuardStatus(true, HomeTunnelState.CredentialsUnavailable),
        )
    }

    @Test
    fun `should never call unprotected ranges connected, connecting or disconnected`() {
        val carriers =
            listOf(
                HomeTunnelState.Connected(Instant.EPOCH),
                HomeTunnelState.Connecting,
                HomeTunnelState.Inactive,
                null,
            )
        for (carrier in carriers) {
            val status = wireGuardStatus(true, carrier, unprotected = true)
            assertEquals(MainConnectionStatus.Unprotected, status)
            assertEquals(R.string.ranges_unprotected_status, statusText(Disconnected, status, true))
            assertNull(connectionNames(Disconnected, status))
            assertNull(wireGuardTrafficNote(Disconnected, status, false))
            assertEquals(MascotImage.Disconnected, mascotFor(Disconnected, status).destination)
            val off = wireGuardStatus(false, carrier, unprotected = true)
            assertEquals(Disconnected, off)
            assertEquals(R.string.ranges_unprotected_status, statusText(Disconnected, off, true))
        }
        assertEquals(R.string.connecting, statusText(Connecting, Disconnected, true))
        assertEquals(R.string.connected, statusText(Connected, Disconnected, true))
    }

    @Test
    fun `should show a neutral conditional pause with or without Mullvad`() {
        val carrier =
            HomeTunnelState.PausedByCondition(
                HomePauseReason.MatchingGroup(HomeConditionGroup(GroupNetwork.Any, "10.4.200.0/24"))
            )
        val paused = wireGuardStatus(true, carrier)
        assertEquals(MainConnectionStatus.Paused, paused)
        assertEquals(Disconnected, wireGuardStatus(false, carrier))
        assertEquals(R.string.home_tunnel_paused, statusText(Disconnected, paused))
        assertEquals(R.string.settings_wireguard_section, connectionNames(Disconnected, paused))
        assertEquals(MascotImage.Disconnected, mascotFor(Disconnected, paused).destination)
        assertEquals(R.string.connected, statusText(Connected, paused))
        assertEquals(R.string.settings_mullvad_section, connectionNames(Connected, paused))
        assertEquals(MascotImage.Mullvad, mascotFor(Connected, paused).destination)
        assertEquals(R.string.error_state, statusText(MainConnectionStatus.Error, paused))
        assertNull(wireGuardTrafficNote(Disconnected, paused, false))
    }

    @Test
    fun `should explain other traffic only for WireGuard alone and an observed lockdown setting`() {
        assertEquals(
            R.string.main_wireguard_direct,
            wireGuardTrafficNote(Disconnected, Connected, false),
        )
        assertEquals(
            R.string.main_wireguard_lockdown,
            wireGuardTrafficNote(Disconnected, Connected, true),
        )
        assertNull(wireGuardTrafficNote(Disconnected, Connected, null))
        assertNull(wireGuardTrafficNote(Connected, Connected, false))
        assertNull(wireGuardTrafficNote(Connecting, Connected, false))
        assertNull(wireGuardTrafficNote(MainConnectionStatus.Blocked, Connected, false))
    }
}
