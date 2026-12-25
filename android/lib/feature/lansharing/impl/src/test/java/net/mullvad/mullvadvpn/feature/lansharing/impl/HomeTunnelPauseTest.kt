package net.mullvad.mullvadvpn.feature.lansharing.impl

import java.util.UUID
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import net.mullvad.mullvadvpn.lib.model.HomePauseReason
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import org.junit.jupiter.api.Test

class HomeTunnelPauseTest {
    private val profile =
        HomeTunnel(
            id = UUID(0, 1),
            enabled = true,
            routedPrefixes = emptyList(),
            peer = HomeTunnel.Peer(emptyList(), "home.example", 51820, emptyList(), null),
            network = HomeTunnel.Network(emptyList(), null, emptyList()),
            secretRef = UUID(0, 2),
        )

    @Test
    fun `should show a pause only while the tunnel is on and paused by a condition`() {
        val paused = HomeTunnelState.PausedByCondition(HomePauseReason.NoMatch)
        assertTrue(showsPause(profile, paused))
        assertFalse(showsPause(profile.copy(enabled = false), paused))
        assertFalse(showsPause(profile, HomeTunnelState.WaitingForNetwork))
        assertFalse(showsPause(profile, null))
    }
}
