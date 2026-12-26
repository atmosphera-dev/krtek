package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import de.mannodermaus.junit5.compose.ComposeContext
import java.util.UUID
import net.mullvad.mullvadvpn.lib.common.toLc
import net.mullvad.mullvadvpn.lib.model.HomeImportDraft
import net.mullvad.mullvadvpn.lib.model.HomeImportPreview
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.screen.test.createEdgeToEdgeComposeExtension
import net.mullvad.mullvadvpn.screen.test.setContentWithTheme
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@OptIn(ExperimentalTestApi::class)
class HomeImportScreenTest {
    @JvmField @RegisterExtension val composeExtension = createEdgeToEdgeComposeExtension()

    private val ranges = listOf("10.14.0.0/24")
    private val preview =
        HomeImportPreview(
            draft = HomeImportDraft("fixture"),
            routedPrefixes = ranges,
            peer = HomeImportPreview.Peer(ranges, "router.example.net", 51820, null),
            network =
                HomeImportPreview.Network(listOf("10.14.0.2/32"), null, emptyList(), emptyList()),
            amneziaWg = true,
            ignored = emptyList(),
        )
    private val tunnel =
        HomeTunnel(
            id = UUID.randomUUID(),
            enabled = false,
            routedPrefixes = ranges,
            peer = HomeTunnel.Peer(ranges, "router.example.net", 51820, List(32) { 1 }, null),
            network = HomeTunnel.Network(listOf("10.14.0.2/32"), null, emptyList()),
            secretRef = UUID.randomUUID(),
            amnezia = HomeTunnel.Amnezia("Jc = 4", headerProtection = false),
        )

    private fun ComposeContext.show(state: LocalNetworkSharingUiState) = setContentWithTheme {
        LocalNetworkSharingScreen(
            state = state.toLc(),
            onBackClick = {},
            onLocalNetworkSharingEnable = {},
            page = PolicySettingsPage.WireGuard,
        )
    }

    @Test
    fun reviewNamesTheProtocolAboveTheEndpoint() = composeExtension.use {
        val editor =
            HomeTunnelEditor.Import(
                requestId = UUID.randomUUID(),
                mode = HomeImportMode.Paste,
                preview = preview,
                routedPrefixes = ranges,
            )
        show(LocalNetworkSharingUiState(lanSharingEnabled = false, homeEditor = editor))
        assertProtocolAbove("Peer endpoint")
    }

    @Test
    fun savedTunnelNamesTheProtocolAboveTheRoutedRanges() = composeExtension.use {
        show(
            LocalNetworkSharingUiState(
                lanSharingEnabled = false,
                policy = LocalNetworkAccess(homeTunnels = listOf(tunnel)),
            )
        )
        assertProtocolAbove("Routed ranges")
    }

    private fun ComposeContext.assertProtocolAbove(label: String) {
        onNodeWithText("AmneziaWG").performScrollTo().assertIsDisplayed()
        val protocol = onNodeWithText("Protocol").getUnclippedBoundsInRoot()
        val next = onNodeWithText(label).getUnclippedBoundsInRoot()
        assertTrue(protocol.bottom <= next.top)
        assertEquals(protocol.left, next.left)
    }

    @Test
    fun pictureStaysInPlaceWhileTheTextOfTheScanChanges() = composeExtension.use {
        val texts =
            listOf(
                "Scanned 1 of 5. Hold still for the next code.",
                "This is a different link. Scanned 1 of 3. Hold still for the next code.",
                "Scanned 2 of 3. Hold still for the next code.",
            )
        val text = mutableStateOf(texts.first())
        val scanning = mutableStateOf(true)
        setContentWithTheme {
            HomeScanContent(text.value, scanning.value, onClose = {}, Modifier.fillMaxSize()) {
                Box(it.testTag("picture"))
            }
        }
        val places = texts.map {
            runOnIdle { text.value = it }
            onNodeWithText(it).assertIsDisplayed()
            onNodeWithTag("picture").getUnclippedBoundsInRoot()
        }
        assertEquals(1, places.distinct().size)
        runOnIdle { scanning.value = false }
        onNodeWithTag("picture").assertDoesNotExist()
        onNodeWithTag("home_tunnel_cancel").assertIsDisplayed()
    }

    @Test
    fun protocolStaysOnOneLineOnANarrowScreenWithLargeText() = composeExtension.use {
        setContentWithTheme {
            val density = LocalDensity.current.density
            CompositionLocalProvider(LocalDensity provides Density(density, fontScale = 2f)) {
                Box(Modifier.width(288.dp)) { HomeProtocolDetails(amneziaWg = true) }
            }
        }
        val layouts = mutableListOf<TextLayoutResult>()
        onNodeWithText("AmneziaWG").performSemanticsAction(SemanticsActions.GetTextLayoutResult) {
            it(layouts)
        }
        val layout = layouts.single()
        assertEquals(1, layout.lineCount)
        assertFalse(layout.isLineEllipsized(0))
        assertTrue(layout.getLineRight(0) <= layout.size.width)
    }
}
