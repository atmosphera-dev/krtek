package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import java.util.UUID
import net.mullvad.mullvadvpn.lib.common.toLc
import net.mullvad.mullvadvpn.lib.model.GroupNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionGroup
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
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNotEquals
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@OptIn(ExperimentalTestApi::class)
class AutoSwitchWireGuardScreenTest {
    @JvmField @RegisterExtension val composeExtension = createEdgeToEdgeComposeExtension()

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
            conditions = HomeConditions(enabled = true, cidrs = listOf(subnet)),
        )
    private val policy = LocalNetworkAccess(homeTunnels = listOf(profile))

    @Test
    fun showsActualPauseAndKeepsUnsavedModePredictionSeparate() = composeExtension.use {
        val state =
            mutableStateOf(
                HomeTunnelEditor.Conditions(policy, HomeConditionsDraft(profile.conditions))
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
            HomeConditions(enabled = true, ssids = listOf(wifi), cidrs = listOf(subnet))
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
    fun activeAutoSwitchWithoutLocationWarnsAndOffersTheRequest() = composeExtension.use {
        val missing = mutableStateOf(true)
        var requests = 0
        val conditional =
            profile.copy(conditions = HomeConditions(enabled = true, ssids = listOf(wifi)))
        setContentWithTheme {
            LocalNetworkSharingScreen(
                state =
                    LocalNetworkSharingUiState(
                            false,
                            policy = LocalNetworkAccess(homeTunnels = listOf(conditional)),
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
        runOnIdle {
            assertEquals(1, requests)
            missing.value = false
        }
        onNodeWithText("Needs location access").assertDoesNotExist()
        onNodeWithTag("home_conditions_allow_location").assertDoesNotExist()
    }

    @Test
    fun offersLocationOnlyForDraftSsidsAndKeepsTheCidrShortcutUsable() = composeExtension.use {
        val draft = mutableStateOf(HomeConditionsDraft(HomeConditions(enabled = true)))
        val status =
            HomeTunnelStatus(
                1u,
                HomeTunnelState.Connecting,
                HomeConditionNetwork(HomeConditionTransport.Wifi, null, listOf("10.4.200.42/26")),
            )
        setContentWithTheme {
            LocalNetworkSharingScreen(
                state =
                    LocalNetworkSharingUiState(
                            false,
                            policy = policy,
                            homeTunnelStatus = status,
                            homeEditor = HomeTunnelEditor.Conditions(policy, draft.value),
                        )
                        .toLc(),
                onBackClick = {},
                onLocalNetworkSharingEnable = {},
                page = PolicySettingsPage.WireGuard,
                homeLocationMissing = true,
                policyActions =
                    LocalPolicyActions(
                        home = { action ->
                            if (action is HomeTunnelAction.UpdateConditions)
                                draft.value = action.update(draft.value)
                        }
                    ),
            )
        }
        onNodeWithTag("home_tunnel_save").assertIsNotEnabled()
        onNodeWithText("Allow Location so Krtek can read Wi-Fi names.").assertDoesNotExist()
        onNodeWithText("Add current Wi-Fi subnet ($subnet)").performScrollTo().performClick()
        onNodeWithText(subnet).assertExists()
        onNodeWithTag("home_tunnel_save").assertIsEnabled()
        assertEquals(listOf(subnet), draft.value.conditions.cidrs)
        runOnIdle { draft.value = draft.value.addSsid(wifi) }
        onNodeWithText("Allow Location so Krtek can read Wi-Fi names.").assertExists()
    }
}
