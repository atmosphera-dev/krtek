package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.dp
import de.mannodermaus.junit5.compose.ComposeContext
import io.mockk.MockKAnnotations
import io.mockk.every
import io.mockk.mockk
import io.mockk.unmockkAll
import io.mockk.verify
import java.time.Duration
import java.time.Instant
import java.time.ZonedDateTime
import java.util.UUID
import net.mullvad.mullvadvpn.lib.model.ActionAfterDisconnect
import net.mullvad.mullvadvpn.lib.model.ConnectionPath
import net.mullvad.mullvadvpn.lib.model.ErrorState
import net.mullvad.mullvadvpn.lib.model.ErrorStateCause
import net.mullvad.mullvadvpn.lib.model.FeatureIndicator
import net.mullvad.mullvadvpn.lib.model.GeoIpLocation
import net.mullvad.mullvadvpn.lib.model.GroupNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionGroup
import net.mullvad.mullvadvpn.lib.model.HomePauseReason
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.InAppNotification
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.MultihopMigrationData
import net.mullvad.mullvadvpn.lib.model.TransportProtocol
import net.mullvad.mullvadvpn.lib.model.TunnelEndpoint
import net.mullvad.mullvadvpn.lib.model.TunnelState
import net.mullvad.mullvadvpn.lib.model.VersionInfo
import net.mullvad.mullvadvpn.lib.ui.tag.CIRCULAR_PROGRESS_INDICATOR_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.CONNECT_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.CONNECT_CARD_HEADER_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.LIST_ITEM_LEADING_ICON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.MAIN_CONNECTION_HERO_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.MAIN_STATUS_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.NOTIFICATION_BANNER_ACTION_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.NOTIFICATION_BANNER_TEXT_ACTION_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.RECONNECT_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.SELECT_LOCATION_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.TOP_BAR_ACCOUNT_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.color.AppAccent
import net.mullvad.mullvadvpn.lib.ui.theme.color.PaletteTokens
import net.mullvad.mullvadvpn.screen.test.createEdgeToEdgeComposeExtension
import net.mullvad.mullvadvpn.screen.test.renderedTextColor
import net.mullvad.mullvadvpn.screen.test.setContentWithTheme
import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@Suppress("LargeClass")
class ConnectScreenTest {
    @OptIn(ExperimentalTestApi::class)
    @JvmField
    @RegisterExtension
    val composeExtension = createEdgeToEdgeComposeExtension()

    private val pausedOnSubnet =
        HomeTunnelState.PausedByCondition(
            HomePauseReason.MatchingGroup(HomeConditionGroup(GroupNetwork.Any, "10.4.200.0/26"))
        )

    @BeforeEach
    fun setup() {
        MockKAnnotations.init(this)
    }

    @AfterEach
    fun teardown() {
        unmockkAll()
    }

    @Suppress("LongParameterList")
    private fun ComposeContext.initScreen(
        state: ConnectUiState = ConnectUiState.INITIAL,
        onDisconnectClick: () -> Unit = {},
        onReconnectClick: () -> Unit = {},
        onConnectClick: () -> Unit = {},
        onCancelClick: () -> Unit = {},
        onSwitchLocationClick: () -> Unit = {},
        onOpenAppListing: () -> Unit = {},
        onManageAccountClick: () -> Unit = {},
        onSettingsClick: () -> Unit = {},
        onAccountClick: () -> Unit = {},
        onDismissNewDeviceClick: () -> Unit = {},
        onChangelogClick: () -> Unit = {},
        onDismissChangelogClick: () -> Unit = {},
        onNavigateToFeature: (FeatureIndicator) -> Unit = {},
        onClickShowWireguardPortSettings: () -> Unit = {},
        onClickShowAndroid16UpgradeInfo: () -> Unit = {},
        onClickDismissAndroid16UpgradeWarning: () -> Unit = {},
        onClickShowMultihopMigrationWizard: (MultihopMigrationData) -> Unit = {},
        onClickDismissMigrateMultihopWarning: () -> Unit = {},
    ) {
        setContentWithTheme {
            ConnectScreen(
                state = state,
                onDisconnectClick = onDisconnectClick,
                onReconnectClick = onReconnectClick,
                onConnectClick = onConnectClick,
                onCancelClick = onCancelClick,
                onSwitchLocationClick = onSwitchLocationClick,
                onOpenAppListing = onOpenAppListing,
                onManageAccountClick = onManageAccountClick,
                onSettingsClick = onSettingsClick,
                onAccountClick = onAccountClick,
                onDismissNewDeviceClick = onDismissNewDeviceClick,
                onChangelogClick = onChangelogClick,
                onDismissChangelogClick = onDismissChangelogClick,
                onNavigateToFeature = onNavigateToFeature,
                onClickShowWireguardPortSettings = onClickShowWireguardPortSettings,
                onClickShowAndroid16UpgradeInfo = onClickShowAndroid16UpgradeInfo,
                onClickDismissAndroid16UpgradeWarning = onClickDismissAndroid16UpgradeWarning,
                onClickShowMultihopMigrationWizard = onClickShowMultihopMigrationWizard,
                onClickDismissMigrateMultihopWarning = onClickDismissMigrateMultihopWarning,
            )
        }
    }

    @Test
    fun testDefaultState() {
        composeExtension.use {
            // Arrange
            initScreen()

            // Assert
            onNode(
                    hasTestTag(MAIN_STATUS_TEST_TAG) and
                        hasAnyAncestor(hasTestTag(MAIN_CONNECTION_HERO_TEST_TAG))
                )
                .assertTextEquals("Disconnected")
            onNodeWithContentDescription("Connect").assertExists()
        }
    }

    @Test
    fun testTopBarSharesCenterLineWithDeviceNameInsideAccountPill() {
        composeExtension.use {
            initScreen(
                state =
                    ConnectUiState.INITIAL.copy(
                        deviceName = "Bright Fly",
                        daysLeftUntilExpiry = 298,
                    )
            )

            val pill = hasTestTag(TOP_BAR_ACCOUNT_BUTTON_TEST_TAG)
            val name = hasText("Bright Fly")
            assertTrue(
                onAllNodes(name and !hasAnyAncestor(pill), useUnmergedTree = true)
                    .fetchSemanticsNodes()
                    .isEmpty(),
                "Device name must not appear outside the account pill",
            )
            val wordmark = onNodeWithText("Krtek").getUnclippedBoundsInRoot()
            val deviceName =
                onNode(name and hasAnyAncestor(pill), useUnmergedTree = true)
                    .getUnclippedBoundsInRoot()
            val expiry =
                onNode(hasText("298 days left") and hasAnyAncestor(pill), useUnmergedTree = true)
                    .getUnclippedBoundsInRoot()
            val accountPill =
                onNodeWithTag(TOP_BAR_ACCOUNT_BUTTON_TEST_TAG)
                    .assertTextEquals("Bright Fly", "298 days left")
                    .getUnclippedBoundsInRoot()
            val settings =
                onNodeWithContentDescription("Settings", useUnmergedTree = true)
                    .getUnclippedBoundsInRoot()

            val centers =
                listOf(wordmark, deviceName, expiry, accountPill, settings).map {
                    (it.top + it.bottom) / 2f
                }
            assertTrue(
                centers.max() - centers.min() <= 1.dp,
                "Expected a shared center line: centers=$centers",
            )
            assertTrue(deviceName.left >= accountPill.left && deviceName.right <= expiry.left)
            assertTrue(expiry.right <= accountPill.right)
        }
    }

    @Test
    fun leadingIconsAndTitlesShareTheSameHorizontalAlignment() {
        composeExtension.use {
            val endpoint: TunnelEndpoint = mockk(relaxed = true)
            val connected = TunnelState.Connected(endpoint, null, emptyList())
            initScreen(state = ConnectUiState.INITIAL.copy(tunnelState = connected))
            val rows =
                listOf(
                    CONNECT_BUTTON_TEST_TAG to "Mullvad",
                    RECONNECT_BUTTON_TEST_TAG to "Reconnect",
                    SELECT_LOCATION_BUTTON_TEST_TAG to "Location",
                )
            val alignments = rows.map { (tag, title) ->
                onNodeWithTag(tag, useUnmergedTree = true).performScrollTo()
                val inRow = hasAnyAncestor(hasTestTag(tag))
                val leadingIcon = hasTestTag(LIST_ITEM_LEADING_ICON_TEST_TAG) and inRow
                val icon = onNode(leadingIcon, useUnmergedTree = true).getUnclippedBoundsInRoot()
                val titleBounds =
                    onNode(hasText(title) and inRow, useUnmergedTree = true)
                        .getUnclippedBoundsInRoot()
                (icon.left + icon.right) / 2f to titleBounds.left
            }
            val (iconCenters, titleStarts) = alignments.unzip()
            assertTrue(titleStarts.max() - titleStarts.min() <= 1.dp, "Title starts: $titleStarts")
            assertTrue(iconCenters.max() - iconCenters.min() <= 1.dp, "Icon centers: $iconCenters")
        }
    }

    @Test
    fun testTopBarTruncatesOnlyTheDeviceName() {
        composeExtension.use {
            val longName = "Bright Fly ".repeat(12).trimEnd()
            initScreen(
                state =
                    ConnectUiState.INITIAL.copy(deviceName = longName, daysLeftUntilExpiry = 298)
            )

            val name = onNodeWithText(longName, useUnmergedTree = true).textLayoutResult()
            assertTrue(name.isLineEllipsized(0))
            onNodeWithText("Krtek").assertFullSingleLine("Krtek")
            onNodeWithText("298 days left", useUnmergedTree = true)
                .assertFullSingleLine("298 days left")
        }
    }

    private fun wireGuard(on: Boolean, carrier: HomeTunnelState): ConnectUiState {
        val tunnel =
            HomeTunnel(
                id = UUID(0, 1),
                enabled = on,
                routedPrefixes = listOf("192.168.80.0/24"),
                peer = HomeTunnel.Peer(emptyList(), "home.test", 51820, emptyList(), null),
                network = HomeTunnel.Network(emptyList(), null, emptyList()),
                secretRef = UUID(0, 2),
            )
        return ConnectUiState.INITIAL.copy(
            wireGuard =
                MainWireGuardState(LocalNetworkAccess(homeTunnels = listOf(tunnel)), carrier)
        )
    }

    private fun wireGuardOn(carrier: HomeTunnelState) = wireGuard(on = true, carrier)

    private fun ComposeContext.assertHeadline(text: String, color: Color) {
        val headline = onNodeWithTag(MAIN_STATUS_TEST_TAG)
        headline.assertTextEquals(text)
        assertEquals(color, headline.renderedTextColor())
    }

    private fun ComposeContext.assertWireGuardStatus(text: String, color: Color) {
        val inRow = hasAnyAncestor(hasTestTag("home_tunnel_enabled"))
        val status = onNode(hasText(text) and inRow, useUnmergedTree = true)
        assertEquals(color, status.renderedTextColor())
    }

    @Test
    fun pausedByAutoSwitchIsGreenInTheHeadlineAndTheRow() {
        composeExtension.use {
            initScreen(state = wireGuardOn(pausedOnSubnet))
            assertWireGuardStatus("Paused on 10.4.200.0/26", AppAccent.GrassGreen.color)
            assertHeadline("Paused", AppAccent.GrassGreen.color)
        }
    }

    @Test
    fun pausedWireGuardKeepsTheMullvadHeadlineColor() {
        composeExtension.use {
            val connected = TunnelState.Connected(mockk(relaxed = true), null, emptyList())
            initScreen(state = wireGuardOn(pausedOnSubnet).copy(tunnelState = connected))
            assertWireGuardStatus("Paused on 10.4.200.0/26", AppAccent.GrassGreen.color)
            assertHeadline("Connected", AppAccent.Default.color)
        }
    }

    private fun assertWireGuardSwitch(on: Boolean, carrier: HomeTunnelState, enabled: Boolean) {
        composeExtension.use {
            initScreen(state = wireGuard(on, carrier))
            val switch = onNodeWithTag("home_tunnel_enabled")
            if (enabled) switch.assertIsEnabled() else switch.assertIsNotEnabled()
        }
    }

    @Test
    fun wireGuardThatNeedsAnotherImportCannotBeTurnedOn() =
        assertWireGuardSwitch(false, HomeTunnelState.CredentialsUnavailable, enabled = false)

    @Test
    fun wireGuardThatNeedsAnotherImportCanBeTurnedOff() =
        assertWireGuardSwitch(true, HomeTunnelState.CredentialsUnavailable, enabled = true)

    @Test
    fun wireGuardThatIsOffCanBeTurnedOn() =
        assertWireGuardSwitch(false, HomeTunnelState.Inactive, enabled = true)

    @Test
    fun waitingForNetworkStaysGrey() {
        composeExtension.use {
            initScreen(state = wireGuardOn(HomeTunnelState.WaitingForNetwork))
            assertWireGuardStatus("Waiting for network", PaletteTokens.Value)
            assertHeadline("Waiting for network", PaletteTokens.Value)
        }
    }

    @Test
    fun waitingForMullvadKeepsTheErrorColor() {
        composeExtension.use {
            initScreen(state = wireGuardOn(HomeTunnelState.WaitingForMullvad))
            assertWireGuardStatus("Waiting for Mullvad", PaletteTokens.NosePink)
            assertHeadline("Disconnected", PaletteTokens.NosePink)
        }
    }

    private fun SemanticsNodeInteraction.assertFullSingleLine(text: String) {
        val layout = textLayoutResult()
        assertEquals(1, layout.lineCount, text)
        assertFalse(layout.isLineEllipsized(0), text)
        assertEquals(text.length, layout.getLineEnd(0, visibleEnd = true), text)
        // Line extents are fractional pixels; measured layout width is integral.
        assertTrue(layout.getLineRight(0) <= layout.size.width + 1, "$text: $layout")
    }

    private fun SemanticsNodeInteraction.textLayoutResult(): TextLayoutResult {
        val results = mutableListOf<TextLayoutResult>()
        performSemanticsAction(SemanticsActions.GetTextLayoutResult) { action ->
            assertTrue(action(results))
        }
        return results.single()
    }

    @Test
    fun testConnectingState() {
        composeExtension.use {
            // Arrange
            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = null,
                        tunnelState = TunnelState.Connecting(null, null, emptyList()),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = InAppNotification.TunnelStateBlocked,
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    )
            )

            // Assert
            onNodeWithTag(CIRCULAR_PROGRESS_INDICATOR_TEST_TAG).assertExists()
            onNodeWithTag(MAIN_STATUS_TEST_TAG).assertTextEquals("Connecting...")
            onNodeWithTag(SELECT_LOCATION_BUTTON_TEST_TAG).assertExists()
            onNodeWithContentDescription("Cancel").assertExists()
            onNodeWithText("Internet blocked while connecting").assertExists()
        }
    }

    @Test
    fun testConnectedState() {
        composeExtension.use {
            // Arrange
            val mockTunnelEndpoint: TunnelEndpoint = mockk(relaxed = true)
            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = null,
                        tunnelState = TunnelState.Connected(mockTunnelEndpoint, null, emptyList()),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = null,
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    )
            )

            // Assert
            onNodeWithTag(MAIN_STATUS_TEST_TAG).assertTextEquals("Connected")
            onNodeWithTag(SELECT_LOCATION_BUTTON_TEST_TAG).assertExists()
            onNodeWithContentDescription("Disconnect").assertExists()
        }
    }

    @Test
    fun testDisconnectingState() {
        composeExtension.use {
            // Arrange
            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = null,
                        tunnelState = TunnelState.Disconnecting(ActionAfterDisconnect.Nothing),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = null,
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    )
            )

            // Assert
            onNodeWithTag(MAIN_STATUS_TEST_TAG).assertTextEquals("Disconnecting...")
            onNodeWithTag(SELECT_LOCATION_BUTTON_TEST_TAG).assertExists()
            onNodeWithContentDescription("Disconnect").assertExists()
        }
    }

    @Test
    fun testDisconnectedState() {
        composeExtension.use {
            // Arrange
            val mockSelectedRelayTitle = "Home"
            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = mockSelectedRelayTitle,
                        tunnelState = TunnelState.Disconnected(),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = null,
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    )
            )

            // Assert
            onNodeWithTag(MAIN_STATUS_TEST_TAG).assertTextEquals("Disconnected")
            onNodeWithText(mockSelectedRelayTitle).assertExists()
            onNodeWithContentDescription("Connect").assertExists()
        }
    }

    @Test
    fun testErrorStateBlocked() {
        composeExtension.use {
            // Arrange
            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = null,
                        tunnelState =
                            TunnelState.Error(ErrorState(ErrorStateCause.StartTunnelError, true)),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification =
                            InAppNotification.TunnelStateError(
                                ErrorState(ErrorStateCause.StartTunnelError, true)
                            ),
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    )
            )

            // Assert
            onNodeWithTag(MAIN_STATUS_TEST_TAG).assertTextEquals("Blocked")
            val inHero = hasAnyAncestor(hasTestTag(MAIN_CONNECTION_HERO_TEST_TAG))
            onNode(hasText("Mullvad") and inHero).assertExists()
            onNode(
                    hasText("Unable to start tunnel connection. You can report this on GitHub.") and
                        inHero
                )
                .assertExists()
            onNodeWithTag(SELECT_LOCATION_BUTTON_TEST_TAG).assertExists()
            onNodeWithContentDescription("Disconnect").assertExists()
            onNodeWithText("BLOCKING INTERNET").assertExists()
        }
    }

    @Test
    fun testErrorStateNotBlocked() {
        composeExtension.use {
            // Arrange
            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = null,
                        tunnelState =
                            TunnelState.Error(ErrorState(ErrorStateCause.StartTunnelError, false)),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification =
                            InAppNotification.TunnelStateError(
                                ErrorState(ErrorStateCause.StartTunnelError, false)
                            ),
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    )
            )

            // Assert
            onNodeWithTag(MAIN_STATUS_TEST_TAG).assertTextEquals("FAILED TO CONNECT")
            onNodeWithTag(SELECT_LOCATION_BUTTON_TEST_TAG).assertExists()
            onNodeWithContentDescription("Dismiss").assertExists()
            onNodeWithText(text = "Critical error (your attention is required)", ignoreCase = true)
                .assertExists()
        }
    }

    @Test
    fun testReconnectingState() {
        composeExtension.use {
            // Arrange
            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = null,
                        tunnelState = TunnelState.Disconnecting(ActionAfterDisconnect.Reconnect),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = InAppNotification.TunnelStateBlocked,
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    )
            )

            // Assert
            onNodeWithTag(CIRCULAR_PROGRESS_INDICATOR_TEST_TAG).assertExists()
            onNodeWithTag(MAIN_STATUS_TEST_TAG).assertTextEquals("Connecting...")
            onNodeWithTag(SELECT_LOCATION_BUTTON_TEST_TAG).assertExists()
            onNodeWithContentDescription("Cancel").assertExists()
            onNodeWithText("Internet blocked while connecting").assertExists()
        }
    }

    @Test
    fun testDisconnectingBlockState() {
        composeExtension.use {
            // Arrange
            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = null,
                        tunnelState = TunnelState.Disconnecting(ActionAfterDisconnect.Block),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = InAppNotification.TunnelStateBlocked,
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    )
            )

            // Assert
            onNodeWithTag(MAIN_STATUS_TEST_TAG).assertTextEquals("Blocking...")
            onNodeWithTag(SELECT_LOCATION_BUTTON_TEST_TAG).assertExists()
            onNodeWithContentDescription("Disconnect").assertExists()
            onNodeWithText("BLOCKING INTERNET").assertExists()
        }
    }

    @Test
    fun testClickSelectLocationButton() {
        composeExtension.use {
            // Arrange
            val mockSelectedRelayItemTitle = "Home"
            val mockedClickHandler: () -> Unit = mockk(relaxed = true)
            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = mockSelectedRelayItemTitle,
                        tunnelState = TunnelState.Disconnected(),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = null,
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    ),
                onSwitchLocationClick = mockedClickHandler,
            )

            // Act
            onNodeWithTag(SELECT_LOCATION_BUTTON_TEST_TAG).performClick()

            // Assert
            verify { mockedClickHandler.invoke() }
        }
    }

    @Test
    fun testOnDisconnectClick() {
        composeExtension.use {
            // Arrange
            val mockTunnelEndpoint: TunnelEndpoint = mockk(relaxed = true)
            val mockedClickHandler: () -> Unit = mockk(relaxed = true)
            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = null,
                        tunnelState = TunnelState.Connected(mockTunnelEndpoint, null, emptyList()),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = null,
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    ),
                onDisconnectClick = mockedClickHandler,
            )

            // Act
            onNodeWithTag(CONNECT_BUTTON_TEST_TAG).performClick()

            // Assert
            verify { mockedClickHandler.invoke() }
        }
    }

    @Test
    fun testOnReconnectClick() {
        composeExtension.use {
            // Arrange
            val mockTunnelEndpoint: TunnelEndpoint = mockk(relaxed = true)
            val mockedClickHandler: () -> Unit = mockk(relaxed = true)
            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = null,
                        tunnelState = TunnelState.Connected(mockTunnelEndpoint, null, emptyList()),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = null,
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    ),
                onReconnectClick = mockedClickHandler,
            )

            // Act
            onNodeWithTag(RECONNECT_BUTTON_TEST_TAG).performClick()

            // Assert
            verify { mockedClickHandler.invoke() }
        }
    }

    @Test
    fun testOnConnectClick() {
        composeExtension.use {
            // Arrange
            val mockedClickHandler: () -> Unit = mockk(relaxed = true)
            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = null,
                        tunnelState = TunnelState.Disconnected(),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = null,
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    ),
                onConnectClick = mockedClickHandler,
            )

            // Act
            onNodeWithTag(CONNECT_BUTTON_TEST_TAG).performClick()

            // Assert
            verify { mockedClickHandler.invoke() }
        }
    }

    @Test
    fun testOnCancelClick() {
        composeExtension.use {
            // Arrange
            val mockedClickHandler: () -> Unit = mockk(relaxed = true)
            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = null,
                        tunnelState = TunnelState.Connecting(null, null, emptyList()),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = null,
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    ),
                onCancelClick = mockedClickHandler,
            )

            // Act
            onNodeWithTag(CONNECT_BUTTON_TEST_TAG).performClick()

            // Assert
            verify { mockedClickHandler.invoke() }
        }
    }

    @Test
    fun showConnectionDetails() {
        composeExtension.use {
            // Arrange
            val mockLocation: GeoIpLocation = mockk(relaxed = true)
            val mockTunnelEndpoint: TunnelEndpoint = mockk(relaxed = true)
            val mockHostName = "Host-Name"
            val inHost = "Host"
            val inPort = 99
            val inProtocol = TransportProtocol.Udp
            every { mockLocation.hostname } returns mockHostName
            every { mockLocation.entryHostname } returns null

            // In
            every { mockTunnelEndpoint.obfuscation } returns null
            every { mockTunnelEndpoint.entryEndpoint } returns null
            every { mockTunnelEndpoint.endpoint.address.address.hostAddress } returns inHost
            every { mockTunnelEndpoint.endpoint.address.port } returns inPort
            every { mockTunnelEndpoint.endpoint.protocol } returns inProtocol

            // Out Ipv4
            val outIpv4 = "ipv4address"
            every { mockLocation.ipv4?.hostAddress } returns outIpv4

            // Out Ipv6
            val outIpv6 = "ipv6address"
            every { mockLocation.ipv6?.hostAddress } returns outIpv6

            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = mockLocation,
                        selectedRelayItemTitle = null,
                        tunnelState =
                            TunnelState.Connected(mockTunnelEndpoint, mockLocation, emptyList()),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = null,
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    )
            )

            // Act
            onNodeWithTag(CONNECT_CARD_HEADER_TEST_TAG).performScrollTo().performClick()

            // Assert
            onNodeWithText(mockHostName).assertExists()
            onNodeWithText("In").assertExists()
            onNodeWithText("$inHost:$inPort UDP").assertExists()

            onNodeWithText("Out IPv4").assertExists()
            onNodeWithText(outIpv4).assertExists()

            onNodeWithText("Out IPv6").assertExists()
            onNodeWithText(outIpv6).assertExists()
        }
    }

    @Test
    fun testUnsupportedVersionNotification() {
        composeExtension.use {
            // Arrange
            val versionInfo = VersionInfo(currentVersion = "1.0", isSupported = false)
            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = null,
                        tunnelState = TunnelState.Connecting(null, null, emptyList()),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = InAppNotification.UnsupportedVersion(versionInfo),
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    )
            )

            // Assert
            onNodeWithText("UNSUPPORTED VERSION").assertExists()
            onNodeWithText(
                    "Your privacy might be at risk with this unsupported app version. Please update now."
                )
                .assertExists()
        }
    }

    @Test
    fun testAccountExpiredNotification() {
        composeExtension.use {
            // Arrange
            val expiryDate = ZonedDateTime.parse("2020-11-11T10:10Z")
            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = null,
                        tunnelState = TunnelState.Connecting(null, null, emptyList()),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification =
                            InAppNotification.AccountExpiry(
                                Duration.between(Instant.now(), expiryDate)
                            ),
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    )
            )

            // Assert
            onNodeWithText("OUT OF TIME").assertExists()
            onNodeWithText("You can add more time via the account view", substring = true)
                .assertExists()
        }
    }

    @Test
    fun testOnUpdateVersionClick() {
        composeExtension.use {
            // Arrange
            val mockedClickHandler: () -> Unit = mockk(relaxed = true)
            val versionInfo = VersionInfo(isSupported = false, currentVersion = "")
            initScreen(
                onOpenAppListing = mockedClickHandler,
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = null,
                        tunnelState = TunnelState.Connecting(null, null, emptyList()),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = InAppNotification.UnsupportedVersion(versionInfo),
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    ),
            )

            // Act
            onNodeWithTag(NOTIFICATION_BANNER_ACTION_TEST_TAG).performClick()

            // Assert
            verify { mockedClickHandler.invoke() }
        }
    }

    @Test
    fun testOnShowAccountClick() {
        composeExtension.use {
            // Arrange
            val mockedClickHandler: () -> Unit = mockk(relaxed = true)
            val expiryDate = ZonedDateTime.parse("2020-11-11T10:10Z")
            initScreen(
                onManageAccountClick = mockedClickHandler,
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = null,
                        tunnelState = TunnelState.Connecting(null, null, emptyList()),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification =
                            InAppNotification.AccountExpiry(
                                Duration.between(Instant.now(), expiryDate)
                            ),
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    ),
            )

            // Act
            onNodeWithTag(NOTIFICATION_BANNER_ACTION_TEST_TAG).performClick()

            // Assert
            verify { mockedClickHandler.invoke() }
        }
    }

    @Test
    fun testOnNewChangelogMessageClick() {
        composeExtension.use {
            // Arrange
            val mockedClickHandler: () -> Unit = mockk(relaxed = true)
            initScreen(
                onChangelogClick = mockedClickHandler,
                state =
                    ConnectUiState(
                        internetLocation = null,
                        selectedRelayItemTitle = null,
                        tunnelState = TunnelState.Connecting(null, null, emptyList()),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = InAppNotification.NewVersionChangelog,
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    ),
            )

            // Act
            onNodeWithTag(NOTIFICATION_BANNER_TEXT_ACTION_TEST_TAG).performClick()

            // Assert
            verify { mockedClickHandler.invoke() }
        }
    }

    @Test
    fun testOpenAccountView() {
        composeExtension.use {
            // Arrange
            val onAccountClickMockk: () -> Unit = mockk(relaxed = true)
            initScreen(state = ConnectUiState.INITIAL, onAccountClick = onAccountClickMockk)

            // Assert
            onNodeWithTag(TOP_BAR_ACCOUNT_BUTTON_TEST_TAG).performClick()

            verify(exactly = 1) { onAccountClickMockk() }
        }
    }

    @Test
    fun showConnectionDetailsObfuscation() {
        composeExtension.use {
            // Arrange
            val mockLocation: GeoIpLocation = mockk(relaxed = true)
            val mockTunnelEndpoint: TunnelEndpoint = mockk(relaxed = true)
            val mockHostName = "Host-Name"
            val inHost = "1.1.1.1"
            val inPort = 99
            val inProtocol = TransportProtocol.Tcp
            every { mockLocation.hostname } returns mockHostName
            every { mockLocation.entryHostname } returns null

            // In
            every {
                mockTunnelEndpoint.obfuscation?.endpoint?.address?.address?.hostAddress
            } returns inHost
            every { mockTunnelEndpoint.obfuscation?.endpoint?.address?.port } returns inPort
            every { mockTunnelEndpoint.obfuscation?.endpoint?.protocol } returns inProtocol

            // Out Ipv4
            val outIpv4 = "ipv4address"
            every { mockLocation.ipv4?.hostAddress } returns outIpv4

            // Out Ipv6
            val outIpv6 = "ipv6address"
            every { mockLocation.ipv6?.hostAddress } returns outIpv6

            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = mockLocation,
                        selectedRelayItemTitle = null,
                        tunnelState =
                            TunnelState.Connected(mockTunnelEndpoint, mockLocation, emptyList()),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = null,
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    )
            )

            // Act
            onNodeWithTag(CONNECT_CARD_HEADER_TEST_TAG).performScrollTo().performClick()

            // Assert
            onNodeWithText(mockHostName).assertExists()
            onNodeWithText("In").assertExists()
            onNodeWithText("$inHost:$inPort TCP").assertExists()

            onNodeWithText("Out IPv4").assertExists()
            onNodeWithText(outIpv4).assertExists()

            onNodeWithText("Out IPv6").assertExists()
            onNodeWithText(outIpv6).assertExists()
        }
    }

    @Test
    fun showConnectionDetailsMultihop() {
        composeExtension.use {
            // Arrange
            val mockLocation: GeoIpLocation = mockk(relaxed = true)
            val mockTunnelEndpoint: TunnelEndpoint = mockk(relaxed = true)
            val mockHostName = "Host-Name"
            val inHost = "8.8.8.8"
            val inPort = 55
            val inProtocol = TransportProtocol.Udp
            every { mockLocation.hostname } returns mockHostName
            every { mockLocation.entryHostname } returns null

            // In
            every { mockTunnelEndpoint.obfuscation } returns null
            every { mockTunnelEndpoint.entryEndpoint?.address?.address?.hostAddress } returns inHost
            every { mockTunnelEndpoint.entryEndpoint?.address?.port } returns inPort
            every { mockTunnelEndpoint.entryEndpoint?.protocol } returns inProtocol

            // Out Ipv4
            val outIpv4 = "ipv4address"
            every { mockLocation.ipv4?.hostAddress } returns outIpv4

            // Out Ipv6
            val outIpv6 = "ipv6address"
            every { mockLocation.ipv6?.hostAddress } returns outIpv6

            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = mockLocation,
                        selectedRelayItemTitle = null,
                        tunnelState =
                            TunnelState.Connected(mockTunnelEndpoint, mockLocation, emptyList()),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = null,
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    )
            )

            // Act
            onNodeWithTag(CONNECT_CARD_HEADER_TEST_TAG).performScrollTo().performClick()

            // Assert
            onNodeWithText(mockHostName).assertExists()
            onNodeWithText("In").assertExists()
            onNodeWithText("$inHost:$inPort UDP").assertExists()

            onNodeWithText("Out IPv4").assertExists()
            onNodeWithText(outIpv4).assertExists()

            onNodeWithText("Out IPv6").assertExists()
            onNodeWithText(outIpv6).assertExists()
        }
    }

    @Test
    fun clickOnFeatureIndicator() {
        composeExtension.use {
            // Arrange
            val mockLocation: GeoIpLocation = mockk(relaxed = true)
            val mockTunnelEndpoint: TunnelEndpoint = mockk(relaxed = true)
            val mockHostName = "Host-Name"
            every { mockLocation.hostname } returns mockHostName
            every { mockLocation.entryHostname } returns null

            // In
            every { mockTunnelEndpoint.obfuscation } returns null

            val mockClickHandler = mockk<(FeatureIndicator) -> Unit>(relaxed = true)

            initScreen(
                state =
                    ConnectUiState(
                        internetLocation = mockLocation,
                        selectedRelayItemTitle = null,
                        tunnelState =
                            TunnelState.Connected(
                                mockTunnelEndpoint,
                                mockLocation,
                                listOf(FeatureIndicator.MULTIHOP),
                            ),
                        locations = emptyList(),
                        hops = ConnectionPath(),
                        deviceName = "",
                        daysLeftUntilExpiry = null,
                        inAppNotification = null,
                        isPlayBuild = false,
                        showMigrationGuideNotificationDot = false,
                    ),
                onNavigateToFeature = mockClickHandler,
            )

            // Act
            onNodeWithText("Active features").performScrollTo().performClick()
            onNode(hasText("Multihop") and !hasText("Active features"))
                .performScrollTo()
                .performClick()

            // Assert
            runOnIdle { verify(exactly = 1) { mockClickHandler.invoke(FeatureIndicator.MULTIHOP) } }
        }
    }
}
