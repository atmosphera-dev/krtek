package net.mullvad.mullvadvpn.lib.model

import java.util.UUID
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import org.junit.jupiter.api.Test

class HomeTunnelSwitchTest {
    private val on =
        HomeTunnel(
            id = UUID(0, 1),
            enabled = true,
            routedPrefixes = emptyList(),
            peer = HomeTunnel.Peer(emptyList(), "home.example", 51820, emptyList(), null),
            network = HomeTunnel.Network(emptyList(), null, emptyList()),
            secretRef = UUID(0, 2),
        )
    private val off = on.copy(enabled = false)

    @Test
    fun `should only turn off a tunnel that has to be imported again`() {
        assertTrue(on.canBeSwitched(HomeTunnelState.CredentialsUnavailable))
        assertFalse(off.canBeSwitched(HomeTunnelState.CredentialsUnavailable))
    }

    @Test
    fun `should turn any other tunnel on and off`() {
        for (state in listOf(HomeTunnelState.Inactive, HomeTunnelState.CarrierFailed, null)) {
            assertTrue(on.canBeSwitched(state))
            assertTrue(off.canBeSwitched(state))
        }
    }
}
