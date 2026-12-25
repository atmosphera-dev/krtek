package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import java.util.UUID
import net.mullvad.mullvadvpn.lib.common.toLc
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
import net.mullvad.mullvadvpn.screen.test.setContentWithTheme
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@OptIn(ExperimentalTestApi::class)
class AutoSwitchWireGuardScreenTest {
    @JvmField @RegisterExtension val composeExtension = createEdgeToEdgeComposeExtension()

    private val wifi = checkNotNull(SsidIdentity.fromUserText("HomeWiFi"))
    private val subnet = "10.4.200.0/26"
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
                HomeTunnelState.PausedByCondition(HomePauseReason.MatchingCidr(subnet)),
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
        onNodeWithText("WireGuard paused").assertExists()
        onNodeWithText("After saving: WireGuard will connect").assertDoesNotExist()
        onNodeWithText("Connect only on matching networks").performScrollTo().performClick()
        onNodeWithText("After saving: WireGuard will connect").assertExists()
        onNodeWithText("WireGuard paused").assertExists()
        onNodeWithTag("home_tunnel_save").assertIsEnabled()
        onNodeWithTag("home_tunnel_cancel").performClick()
        onNodeWithText("Discard changes?").assertExists()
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
