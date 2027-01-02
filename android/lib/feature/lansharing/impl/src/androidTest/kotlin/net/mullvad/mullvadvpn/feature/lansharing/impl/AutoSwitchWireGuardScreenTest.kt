package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.InputMode
import androidx.compose.ui.input.InputModeManager
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalInputModeManager
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isFocused
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.pressKey
import androidx.compose.ui.test.requestFocus
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import androidx.test.platform.app.InstrumentationRegistry
import de.mannodermaus.junit5.compose.ComposeContext
import java.util.UUID
import net.mullvad.mullvadvpn.lib.common.toLc
import net.mullvad.mullvadvpn.lib.model.GroupNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionGroup
import net.mullvad.mullvadvpn.lib.model.HomeConditionMode
import net.mullvad.mullvadvpn.lib.model.HomeConditionNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionTransport
import net.mullvad.mullvadvpn.lib.model.HomeConditions
import net.mullvad.mullvadvpn.lib.model.HomePauseReason
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.HomeTunnelStatus
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.SsidIdentity
import net.mullvad.mullvadvpn.screen.test.createEdgeToEdgeComposeExtension
import net.mullvad.mullvadvpn.screen.test.renderedTextColor
import net.mullvad.mullvadvpn.screen.test.setContentWithTheme
import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNotEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@OptIn(ExperimentalTestApi::class)
class AutoSwitchWireGuardScreenTest {
    @JvmField @RegisterExtension val composeExtension = createEdgeToEdgeComposeExtension()

    /** A test with a keyboard ends touch mode for the whole device, and for all later tests. */
    @AfterEach
    fun returnToTouchMode() {
        InstrumentationRegistry.getInstrumentation().setInTouchMode(true)
    }

    private val wifi = checkNotNull(SsidIdentity.fromUserText("HomeWiFi"))
    private val subnet = "10.4.200.0/26"
    private val grassGreen = Color(0xFF6EC244)
    private val profile =
        HomeTunnel(
            id = UUID.randomUUID(),
            enabled = true,
            routedPrefixes = listOf("192.168.80.0/24"),
            peer =
                HomeTunnel.Peer(
                    listOf("192.168.80.0/24"),
                    "home.test",
                    51820,
                    List(32) { 0 },
                    null,
                ),
            network = HomeTunnel.Network(listOf("10.14.0.2/32"), null, emptyList()),
            secretRef = UUID.randomUUID(),
            conditions = conditionsOf(HomeConditionGroup(GroupNetwork.Any, subnet)),
        )

    private fun conditionsOf(vararg groups: HomeConditionGroup) =
        HomeConditions(enabled = true, groups = groups.toList())

    private val policy = LocalNetworkAccess(homeTunnels = listOf(profile))

    @Test
    fun showsActualPauseAndKeepsUnsavedModePredictionSeparate() = composeExtension.use {
        val state =
            mutableStateOf(
                HomeTunnelEditor.Conditions(policy, HomeConditionsDraft.from(profile.conditions))
            )
        val status =
            HomeTunnelStatus(
                1u,
                HomeTunnelState.PausedByCondition(
                    HomePauseReason.MatchingGroup(HomeConditionGroup(GroupNetwork.Any, subnet))
                ),
                HomeConditionNetwork(HomeConditionTransport.Wifi, wifi, listOf("10.4.200.42/26")),
            )
        setContentWithTheme {
            LocalNetworkSharingScreen(
                state =
                    LocalNetworkSharingUiState(
                            false,
                            policy = policy,
                            homeTunnelStatus = status,
                            homeEditor = state.value,
                        )
                        .toLc(),
                onBackClick = {},
                onLocalNetworkSharingEnable = {},
                page = PolicySettingsPage.WireGuard,
                policyActions =
                    LocalPolicyActions(
                        home = { action ->
                            when (action) {
                                is HomeTunnelAction.UpdateConditions ->
                                    state.value =
                                        state.value.copy(draft = action.update(state.value.draft))
                                HomeTunnelAction.CloseConditions ->
                                    state.value = state.value.copy(confirmDiscard = true)
                                else -> Unit
                            }
                        }
                    ),
            )
        }
        onNodeWithText("Auto-switch WireGuard").assertExists()
        onNodeWithText("Currently on HomeWiFi (10.4.200.42/26)").assertExists()
        assertEquals(grassGreen, onNodeWithText("WireGuard paused").renderedTextColor())
        onNodeWithText("After saving: WireGuard will connect").assertDoesNotExist()
        onNodeWithText("Connect only on matching networks").performScrollTo().performClick()
        onNodeWithText("After saving: WireGuard will connect").assertExists()
        assertNotEquals(
            grassGreen,
            onNodeWithText("After saving: WireGuard will connect").renderedTextColor(),
        )
        onNodeWithText("WireGuard paused").assertExists()
        onNodeWithTag("home_tunnel_save").assertIsEnabled()
        onNodeWithTag("home_tunnel_cancel").performClick()
        onNodeWithText("Discard changes?").assertExists()
    }

    @Test
    fun showsThePauseReasonInGreenAndKeepsTheLocationWarningGrey() = composeExtension.use {
        val missing = mutableStateOf(false)
        val conditions =
            conditionsOf(
                HomeConditionGroup(GroupNetwork.Wifi(wifi)),
                HomeConditionGroup(GroupNetwork.Any, subnet),
            )
        val status =
            HomeTunnelStatus(
                1u,
                HomeTunnelState.PausedByCondition(
                    HomePauseReason.MatchingGroup(HomeConditionGroup(GroupNetwork.Any, subnet))
                ),
                HomeConditionNetwork(HomeConditionTransport.Wifi, wifi, listOf("10.4.200.42/26")),
            )
        var grey = Color.Unspecified
        setContentWithTheme {
            val onSurfaceVariant = MaterialTheme.colorScheme.onSurfaceVariant
            SideEffect { grey = onSurfaceVariant }
            LocalNetworkSharingScreen(
                state =
                    LocalNetworkSharingUiState(
                            false,
                            policy =
                                LocalNetworkAccess(
                                    homeTunnels = listOf(profile.copy(conditions = conditions))
                                ),
                            homeTunnelStatus = status,
                        )
                        .toLc(),
                onBackClick = {},
                onLocalNetworkSharingEnable = {},
                page = PolicySettingsPage.WireGuard,
                homeLocationMissing = missing.value,
            )
        }
        val reasons = onAllNodesWithText("Paused on $subnet", useUnmergedTree = true)
        reasons.assertCountEquals(2)
        assertEquals(grassGreen, reasons[0].renderedTextColor())
        assertEquals(grassGreen, reasons[1].renderedTextColor())
        runOnIdle { missing.value = true }
        val warning = onNodeWithText("Needs location access", useUnmergedTree = true)
        assertEquals(grey, warning.renderedTextColor())
        assertEquals(grassGreen, reasons.assertCountEquals(1)[0].renderedTextColor())
    }

    @Test
    fun autoSwitchWithoutLocationWarnsAndOffersTheRequest() = composeExtension.use {
        val missing = mutableStateOf(true)
        var requests = 0
        val conditions = conditionsOf(HomeConditionGroup(GroupNetwork.Wifi(wifi)))
        val conditional = mutableStateOf(profile.copy(conditions = conditions))
        setContentWithTheme {
            LocalNetworkSharingScreen(
                state =
                    LocalNetworkSharingUiState(
                            false,
                            policy = LocalNetworkAccess(homeTunnels = listOf(conditional.value)),
                        )
                        .toLc(),
                onBackClick = {},
                onLocalNetworkSharingEnable = {},
                page = PolicySettingsPage.WireGuard,
                homeLocationMissing = missing.value,
                onRequestHomeLocation = { requests++ },
            )
        }
        onNodeWithText("Needs location access").performScrollTo().assertExists()
        onNodeWithTag("home_conditions_allow_location").performScrollTo().performClick()
        // These conditions say where home is, also while the tunnel is off.
        runOnIdle {
            assertEquals(1, requests)
            conditional.value = conditional.value.copy(enabled = false)
        }
        onNodeWithText("Needs location access").assertExists()
        // Beside the warning there is no room for it.
        onNodeWithText("WireGuard off").assertDoesNotExist()
        val connectOnly = conditions.copy(mode = HomeConditionMode.ConnectOnlyOnMatch)
        runOnIdle { conditional.value = conditional.value.copy(conditions = connectOnly) }
        onNodeWithText("Needs location access").assertDoesNotExist()
        onNodeWithText("WireGuard off").assertExists()
        runOnIdle { conditional.value = profile.copy(conditions = conditions) }
        onNodeWithText("Needs location access").assertExists()
        runOnIdle { missing.value = false }
        onNodeWithText("Needs location access").assertDoesNotExist()
        onNodeWithTag("home_conditions_allow_location").assertDoesNotExist()
    }

    private val onWifi =
        HomeTunnelStatus(
            1u,
            HomeTunnelState.Connecting,
            HomeConditionNetwork(HomeConditionTransport.Wifi, wifi, listOf("10.4.200.42/26")),
        )

    private fun ComposeContext.setEditor(
        draft: MutableState<HomeConditionsDraft>,
        status: State<HomeTunnelStatus>,
        locationMissing: Boolean = false,
        fontScale: Float = 1f,
        onInputMode: (InputModeManager) -> Unit = {},
    ) = setContentWithTheme {
        onInputMode(LocalInputModeManager.current)
        val density = Density(LocalDensity.current.density, fontScale)
        CompositionLocalProvider(LocalDensity provides density) {
            LocalNetworkSharingScreen(
                state =
                    LocalNetworkSharingUiState(
                            false,
                            policy = policy,
                            homeTunnelStatus = status.value,
                            homeEditor = HomeTunnelEditor.Conditions(policy, draft.value),
                        )
                        .toLc(),
                onBackClick = {},
                onLocalNetworkSharingEnable = {},
                page = PolicySettingsPage.WireGuard,
                homeLocationMissing = locationMissing,
                policyActions =
                    LocalPolicyActions(
                        home = { action ->
                            if (action is HomeTunnelAction.UpdateConditions)
                                draft.value = action.update(draft.value)
                        }
                    ),
            )
        }
    }

    private fun ComposeContext.chooseNetwork(index: Int, choice: GroupNetworkChoice) {
        onNodeWithTag("home_conditions_network_$index").performScrollTo().performClick()
        onNodeWithTag("home_conditions_network_${choice.name}").performClick()
    }

    @Test
    fun offersLocationOnlyForWifiNamesAndKeepsTheSubnetShortcutUsable() = composeExtension.use {
        val draft = mutableStateOf(HomeConditionsDraft(enabled = true))
        val unnamed = onWifi.copy(network = onWifi.network?.copy(ssid = null))
        setEditor(draft, mutableStateOf(unnamed), locationMissing = true)
        onNodeWithTag("home_tunnel_save").assertIsNotEnabled()
        onNodeWithText("Add a group.").assertExists()
        onNodeWithText("Allow Location so Krtek can read Wi-Fi names.").assertDoesNotExist()
        onNodeWithText("Add current Wi-Fi").performScrollTo().assertIsNotEnabled()
        onNodeWithText("Add current Wi-Fi subnet ($subnet)").performScrollTo().performClick()
        onNodeWithTag("home_conditions_cidr_0").assertTextContains(subnet)
        onNodeWithTag("home_tunnel_save").assertIsEnabled()
        onNodeWithText("Add current Wi-Fi subnet ($subnet)").assertIsNotEnabled()
        chooseNetwork(0, GroupNetworkChoice.Wifi)
        onNodeWithText("Allow Location so Krtek can read Wi-Fi names.").assertExists()
    }

    @Test
    fun asksForTheNameOnlyWithItsNetworkAndBringsATypedOneBack() = composeExtension.use {
        val draft = mutableStateOf(HomeConditionsDraft(enabled = true))
        setEditor(draft, mutableStateOf(onWifi))
        onNodeWithTag("home_conditions_add_group").performScrollTo().performClick()
        onNode(hasText("Any network") and hasAnyAncestor(hasTestTag("home_conditions_network_0")))
            .assertExists()
        onNodeWithText("Choose a network or enter an IP range for each group.").assertExists()
        for (choice in GroupNetworkChoice.entries.filter { it != GroupNetworkChoice.Wifi }) {
            if (draft.value.groups.single().network != choice) chooseNetwork(0, choice)
            onNodeWithTag("home_conditions_ssid_0").assertDoesNotExist()
        }
        chooseNetwork(0, GroupNetworkChoice.Wifi)
        onNodeWithTag("home_conditions_ssid_0").performScrollTo().performTextInput("Burrow")
        chooseNetwork(0, GroupNetworkChoice.Ethernet)
        onNodeWithTag("home_conditions_ssid_0").assertDoesNotExist()
        chooseNetwork(0, GroupNetworkChoice.Wifi)
        onNodeWithTag("home_conditions_ssid_0").assertTextContains("Burrow")
    }

    @Test
    fun marksTheGroupThatMatchesWithoutMovingAnything() = composeExtension.use {
        val draft =
            mutableStateOf(
                HomeConditionsDraft.from(
                    conditionsOf(
                        HomeConditionGroup(GroupNetwork.Wifi(wifi), subnet),
                        HomeConditionGroup(GroupNetwork.Ethernet, "10.4.0.0/16"),
                    )
                )
            )
        val status = mutableStateOf(onWifi)
        setEditor(draft, status)
        fun places() =
            listOf("home_conditions_group_0", "home_conditions_group_1").map {
                onNodeWithTag(it).getUnclippedBoundsInRoot()
            } + onNodeWithTag("home_conditions_add_group").getUnclippedBoundsInRoot()
        fun mark(index: Int) =
            onNode(
                hasText("Matches now") and
                    hasAnyAncestor(hasTestTag("home_conditions_group_$index"))
            )
        val before = places()
        mark(0).assertExists()
        mark(1).assertDoesNotExist()
        val cable =
            HomeConditionNetwork(HomeConditionTransport.Ethernet, null, listOf("10.4.0.7/16"))
        runOnIdle { status.value = onWifi.copy(revision = 2u, network = cable) }
        mark(0).assertDoesNotExist()
        mark(1).assertExists()
        assertEquals(before, places())
        // An edit that is not saved yet brings the line on what it will do.
        runOnIdle { draft.value = draft.value.copy(mode = HomeConditionMode.ConnectOnlyOnMatch) }
        onNodeWithText("After saving: WireGuard will connect").assertExists()
        assertEquals(before, places())
        val second = draft.value.groups[1].id
        runOnIdle { draft.value = draft.value.edited(second) { it.copy(range = "10.4.0") } }
        // At the field and above "Save".
        onAllNodesWithText("Enter an IP range like 192.168.1.0/24.", useUnmergedTree = true)
            .assertCountEquals(2)
        assertEquals(before, places())
    }

    @Test
    fun showsTheWholeMarkWithALargeFont() = composeExtension.use {
        val draft = mutableStateOf(HomeConditionsDraft.from(profile.conditions))
        val status = mutableStateOf(onWifi)
        setEditor(draft, status, fontScale = 2f)
        val card = onNodeWithTag("home_conditions_group_0")
        // In whole pixels. Bounds in dp are rounded differently after the card has moved.
        val before = card.performScrollTo().fetchSemanticsNode().size.height
        val layouts = mutableListOf<TextLayoutResult>()
        onNodeWithText("Matches now").performSemanticsAction(SemanticsActions.GetTextLayoutResult) {
            it(layouts)
        }
        assertEquals(1, layouts.single().lineCount)
        assertFalse(layouts.single().isLineEllipsized(0))
        runOnIdle { status.value = onWifi.copy(revision = 2u, network = null) }
        onNodeWithText("Matches now").assertDoesNotExist()
        assertEquals(before, card.fetchSemanticsNode().size.height)
    }

    @Test
    fun movesTheFocusToANewGroupAndAfterARemovedOne() = composeExtension.use {
        val draft = mutableStateOf(HomeConditionsDraft(enabled = true))
        lateinit var input: InputModeManager
        setEditor(draft, mutableStateOf(onWifi)) { input = it }
        runOnIdle { input.requestInputMode(InputMode.Keyboard) }
        repeat(3) {
            onNodeWithTag("home_conditions_add_group").performScrollTo().requestFocus()
            onNodeWithTag("home_conditions_add_group").performKeyInput { pressKey(Key.Enter) }
            focusedWithin("home_conditions_network_$it").assertExists()
        }
        for (index in listOf(0, 1)) {
            onNodeWithTag("home_conditions_remove_$index").requestFocus()
            onNodeWithTag("home_conditions_remove_$index").performKeyInput { pressKey(Key.Enter) }
            onNodeWithTag("home_conditions_remove_0").assertIsFocused()
        }
        onNodeWithTag("home_conditions_remove_0").performKeyInput { pressKey(Key.Enter) }
        onNodeWithTag("home_conditions_add_group").assertIsFocused()
    }

    @Test
    fun keepsTheFocusOnAControlThatWorksWhileTheConditionsAreOff() = composeExtension.use {
        val valid = HomeConditionsDraft.from(profile.conditions)
        val draft = mutableStateOf(HomeConditionsDraft())
        lateinit var input: InputModeManager
        setEditor(draft, mutableStateOf(onWifi)) { input = it }
        runOnIdle { input.requestInputMode(InputMode.Keyboard) }
        val empty = ConditionGroupDraft()
        for (groups in listOf(valid.groups + empty, listOf(empty) + valid.groups, listOf(empty))) {
            val removed = groups.indexOf(empty)
            runOnIdle { draft.value = HomeConditionsDraft(enabled = false, groups = groups) }
            val remove = onNodeWithTag("home_conditions_remove_$removed")
            remove.performScrollTo().requestFocus()
            remove.assertIsFocused()
            remove.performKeyInput { pressKey(Key.Enter) }
            runOnIdle { assertEquals(groups - empty, draft.value.groups) }
            onNodeWithTag("home_conditions_enable").assertIsFocused().assertIsEnabled()
        }
        // It works, and the groups can be used again.
        onNodeWithTag("home_conditions_enable").performKeyInput { pressKey(Key.Enter) }
        runOnIdle { assertTrue(draft.value.enabled) }
        onNodeWithTag("home_conditions_add_group").assertIsEnabled()
    }

    private fun ComposeContext.focusedWithin(tag: String) =
        onNode(isFocused() and (hasTestTag(tag) or hasAnyAncestor(hasTestTag(tag))), true)

    @Test
    fun showsButLocksTheGroupsWhileTheConditionsAreOff() = composeExtension.use {
        val draft =
            mutableStateOf(
                HomeConditionsDraft.from(profile.conditions)
                    .withGroup(ConditionGroupDraft())
                    .copy(enabled = false)
            )
        setEditor(draft, mutableStateOf(onWifi))
        onNodeWithTag("home_conditions_cidr_0").assertIsNotEnabled()
        onNodeWithTag("home_conditions_add_group").assertIsNotEnabled()
        onNodeWithText("Matches now").assertDoesNotExist()
        onNodeWithContentDescription("Remove Group 1").assertIsNotEnabled()
        // The one that keeps the page from being saved can go.
        onNodeWithTag("home_tunnel_save").assertIsNotEnabled()
        onNodeWithContentDescription("Remove Group 2").performScrollTo().performClick()
        onNodeWithTag("home_tunnel_save").assertIsEnabled()
    }
}
