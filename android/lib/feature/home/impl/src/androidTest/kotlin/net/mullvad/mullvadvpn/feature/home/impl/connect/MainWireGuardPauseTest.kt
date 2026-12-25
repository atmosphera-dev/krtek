package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.compose.foundation.layout.Column
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import net.mullvad.mullvadvpn.lib.model.HomePauseReason
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.ui.tag.MAIN_STATUS_TEST_TAG
import net.mullvad.mullvadvpn.screen.test.createEdgeToEdgeComposeExtension
import net.mullvad.mullvadvpn.screen.test.renderedTextColor
import net.mullvad.mullvadvpn.screen.test.setContentWithTheme
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@OptIn(ExperimentalTestApi::class)
class MainWireGuardPauseTest {
    @JvmField @RegisterExtension val composeExtension = createEdgeToEdgeComposeExtension()

    @Test
    fun onlyThePauseReasonIsGreen() = composeExtension.use {
        val subnet = "10.4.200.0/26"
        val carrier =
            mutableStateOf<HomeTunnelState>(
                HomeTunnelState.PausedByCondition(HomePauseReason.MatchingCidr(subnet))
            )
        var grey = Color.Unspecified
        setContentWithTheme {
            val onSurfaceVariant = MaterialTheme.colorScheme.onSurfaceVariant
            SideEffect { grey = onSurfaceVariant }
            val state =
                ConnectUiState.INITIAL.copy(
                    wireGuard = MainWireGuardState(carrier = carrier.value)
                )
            val status = wireGuardStatus(true, carrier.value)
            Column {
                MainConnectionHero(state, MainConnectionStatus.Disconnected, status, true)
                MainWireGuardGroup(state.wireGuard, status, { _, _ -> }, null)
            }
        }
        val reason = onNodeWithText("Paused on $subnet", useUnmergedTree = true)
        assertEquals(Color(0xFF6EC244), reason.renderedTextColor())
        val headline = onNodeWithTag(MAIN_STATUS_TEST_TAG)
        headline.assertTextEquals("Paused")
        assertEquals(grey, headline.renderedTextColor())

        runOnIdle { carrier.value = HomeTunnelState.WaitingForNetwork }
        reason.assertDoesNotExist()
        val waiting = onAllNodesWithText("Waiting for network", useUnmergedTree = true)
        waiting.assertCountEquals(2)
        assertEquals(grey, waiting[0].renderedTextColor())
        assertEquals(grey, waiting[1].renderedTextColor())
    }
}
