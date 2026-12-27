package net.mullvad.mullvadvpn.feature.lansharing.impl

import kotlin.test.assertEquals
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import org.junit.jupiter.api.Test

class HomeTunnelOffStatusTest {
    @Test
    fun `should ask for another import while a tunnel with unusable settings is off`() {
        assertEquals(
            "Tunnel keys are unavailable. Import the configuration again.",
            englishText(offStatus(HomeTunnelState.CredentialsUnavailable)),
        )
    }

    @Test
    fun `should call any other tunnel that is off just that`() {
        for (state in listOf(HomeTunnelState.Inactive, HomeTunnelState.Connecting, null)) {
            assertEquals("Off", englishText(offStatus(state)))
        }
    }
}
