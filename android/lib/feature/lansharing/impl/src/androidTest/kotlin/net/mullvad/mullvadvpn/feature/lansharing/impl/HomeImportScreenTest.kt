package net.mullvad.mullvadvpn.feature.lansharing.impl

import android.content.pm.PackageManager.FEATURE_CAMERA
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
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
import androidx.test.platform.app.InstrumentationRegistry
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
import org.junit.jupiter.api.Assumptions.assumeTrue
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

    private val packageManager
        get() = InstrumentationRegistry.getInstrumentation().targetContext.packageManager

    private fun uiState(editor: HomeTunnelEditor? = null, tunnel: HomeTunnel? = null) =
        LocalNetworkSharingUiState(
            lanSharingEnabled = false,
            homeEditor = editor,
            policy = LocalNetworkAccess(homeTunnels = listOfNotNull(tunnel)),
        )

    @Composable
    private fun WireGuardPage(state: LocalNetworkSharingUiState) {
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
        setContentWithTheme { WireGuardPage(uiState(editor = editor)) }
        assertProtocolAbove("Peer endpoint")
    }

    @Test
    fun savedTunnelNamesTheProtocolAboveTheRoutedRanges() = composeExtension.use {
        setContentWithTheme { WireGuardPage(uiState(tunnel = tunnel)) }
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
        assumeTrue(packageManager.hasSystemFeature(FEATURE_CAMERA), "This needs a camera")
        val scan = HomeTunnelEditor.Import(UUID.randomUUID(), HomeImportMode.Scan)
        val editor = mutableStateOf(scan)
        setContentWithTheme { WireGuardPage(uiState(editor = editor.value)) }
        val places =
            listOf(
                    null to "Point the camera at a WireGuard or Amnezia QR code.",
                    HomeScanProgress(1, 5) to "Scanned 1 of 5. Hold still for the next code.",
                    HomeScanProgress(1, 3, differentLink = true) to
                        "This is a different link. Scanned 1 of 3. Hold still for the next code.",
                    HomeScanProgress(2, 3) to "Scanned 2 of 3. Hold still for the next code.",
                )
                .map { (progress, text) ->
                    runOnIdle { editor.value = scan.copy(scan = progress) }
                    onNodeWithText(text).assertIsDisplayed()
                    onNodeWithTag("home_tunnel_camera").getUnclippedBoundsInRoot()
                }
        assertEquals(1, places.distinct().size)
        runOnIdle { editor.value = scan.copy(scan = HomeScanProgress(3, 3), previewLoading = true) }
        onNodeWithText("Scanned 3 of 3. Reading configuration...").assertIsDisplayed()
        onNodeWithTag("home_tunnel_camera").assertDoesNotExist()
        onNodeWithTag("home_tunnel_cancel").assertIsDisplayed()
    }

    @Test
    fun protocolStaysOnOneLineOnANarrowScreenWithLargeText() = composeExtension.use {
        setContentWithTheme {
            val density = LocalDensity.current.density
            CompositionLocalProvider(LocalDensity provides Density(density, fontScale = 2f)) {
                Box(Modifier.width(320.dp)) { WireGuardPage(uiState(tunnel = tunnel)) }
            }
        }
        val layouts = mutableListOf<TextLayoutResult>()
        onNodeWithText("AmneziaWG").performScrollTo().performSemanticsAction(
            SemanticsActions.GetTextLayoutResult
        ) {
            it(layouts)
        }
        val layout = layouts.single()
        assertEquals(1, layout.lineCount)
        assertFalse(layout.isLineEllipsized(0))
        assertTrue(layout.getLineRight(0) <= layout.size.width)
    }
}
