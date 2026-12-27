package net.mullvad.mullvadvpn.feature.settings.impl.tools

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import net.mullvad.mullvadvpn.lib.model.DnsCheckAnswer
import net.mullvad.mullvadvpn.lib.model.DnsCheckOutcome
import net.mullvad.mullvadvpn.lib.model.ToolBlockReason
import net.mullvad.mullvadvpn.lib.model.ToolRoute
import net.mullvad.mullvadvpn.lib.model.ToolRouteKind
import net.mullvad.mullvadvpn.screen.test.createEdgeToEdgeComposeExtension
import net.mullvad.mullvadvpn.screen.test.setContentWithTheme
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@OptIn(ExperimentalTestApi::class)
class ToolScreensTest {
    @JvmField @RegisterExtension val composeExtension = createEdgeToEdgeComposeExtension()

    @Test
    fun pendingPingDisplaysItsRouteAndHandlesStop() = composeExtension.use {
        var stops = 0
        setContentWithTheme {
            PingScreen(
                PingState(
                    "192.0.2.10",
                    running = true,
                    destination = "192.0.2.10",
                    route = ToolRoute(ToolRouteKind.DIRECT),
                ),
                onEdit = {},
                onPing = {},
                onStop = { stops++ },
                onBack = {},
            )
        }
        onNodeWithText("Direct (no VPN)").performScrollTo().assertIsDisplayed()
        onNodeWithTag("tools_probe_action").performScrollTo().performClick()
        runOnIdle { assertEquals(1, stops) }
    }

    @Test
    fun pingOutsideOfTheAllowedIpsDisplaysThatNothingWasSent() = composeExtension.use {
        val route =
            ToolRoute(
                ToolRouteKind.BLOCKED,
                ToolBlockReason.NOT_IN_ALLOWED_IPS,
                range = "10.9.0.0/16",
            )
        setContentWithTheme {
            PingScreen(
                PingState("10.9.0.1", destination = "10.9.0.1", route = route),
                {},
                {},
                {},
                {},
            )
        }
        onNodeWithText("Blocked").performScrollTo().assertIsDisplayed()
        onNodeWithText("Nothing sent. Not in the Allowed IPs of the tunnel.")
            .performScrollTo()
            .assertIsDisplayed()
    }

    @Test
    fun blockedDnsDisplaysServfailWithoutAServer() = composeExtension.use {
        val route =
            ToolRoute(
                ToolRouteKind.BLOCKED,
                ToolBlockReason.SPLIT_DNS_UNAVAILABLE,
                suffix = "home.",
            )
        val result = DnsCheckAnswer(false, DnsCheckOutcome.BLOCKED, 2, emptyList(), 0L, null, route)
        setContentWithTheme {
            DnsCheckScreen(DnsCheckState("nas.home", answers = listOf(result)), {}, {}, {})
        }
        onNodeWithText("None - no query sent").performScrollTo().assertIsDisplayed()
        onNodeWithText("SERVFAIL").performScrollTo().assertIsDisplayed()
    }
}
