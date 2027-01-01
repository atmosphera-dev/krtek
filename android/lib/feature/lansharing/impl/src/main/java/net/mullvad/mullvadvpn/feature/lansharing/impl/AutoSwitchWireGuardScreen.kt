package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import net.mullvad.mullvadvpn.lib.model.HomeConditionMode
import net.mullvad.mullvadvpn.lib.model.HomeConditionNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionTransport
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.HomeTunnelStatus
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SelectableListItem
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SwitchListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.OutlinedPanel
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.SectionHeading
import net.mullvad.mullvadvpn.lib.ui.resource.R as CommonR
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaInactive
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaInvisible
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaVisible
import net.mullvad.mullvadvpn.lib.ui.theme.color.paused

@Composable
internal fun AutoSwitchWireGuardScreen(
    editor: HomeTunnelEditor.Conditions,
    state: LocalNetworkSharingUiState,
    locationMissing: Boolean,
    onRequestLocation: () -> Unit,
    onAction: (HomeTunnelAction) -> Unit,
    onClose: () -> Unit,
    modifier: Modifier,
) {
    val profile = state.policy.homeTunnels.singleOrNull() ?: editor.expected.homeTunnels.single()
    val draft = editor.draft
    val onUpdate: ((HomeConditionsDraft) -> HomeConditionsDraft) -> Unit = {
        onAction(HomeTunnelAction.UpdateConditions(it))
    }
    HomeEditorLayout(
        modifier = modifier.testTag("home_conditions_editor"),
        title = null,
        save = R.string.home_tunnel_save,
        error =
            (state.error?.let { R.string.home_conditions_save_failed } ?: draft.saveProblem)?.let {
                stringResource(it)
            },
        canSave = draft.saveProblem == null,
        canCancel = !state.saving,
        onSave = { onAction(HomeTunnelAction.SaveConditions) },
        onCancel = onClose,
    ) {
        HomeConditionsForm(draft, profile, state.homeTunnelStatus, state.saving, onUpdate)
        if (draft.usesWifiNames && locationMissing) {
            Text(stringResource(R.string.home_conditions_allow_location))
            PrimaryTextButton(
                text = stringResource(R.string.home_conditions_allow),
                isEnabled = !state.saving,
                onClick = onRequestLocation,
            )
        }
    }
    if (editor.confirmDiscard) {
        LocalPolicyConfirmation(
            title = R.string.local_access_discard_title,
            confirm = R.string.local_access_discard,
            cancel = R.string.local_access_keep_editing,
            onConfirm = { onAction(HomeTunnelAction.DiscardConditions) },
            onCancel = { onAction(HomeTunnelAction.KeepConditions) },
            destructive = true,
        )
    }
}

@Composable
private fun HomeConditionsForm(
    draft: HomeConditionsDraft,
    profile: HomeTunnel,
    status: HomeTunnelStatus?,
    saving: Boolean,
    onUpdate: ((HomeConditionsDraft) -> HomeConditionsDraft) -> Unit,
) {
    val enableFocus = remember { FocusRequester() }
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.sectionSpacing)) {
        ListGroup {
            SwitchListItem(
                modifier = Modifier.focusRequester(enableFocus),
                title = stringResource(R.string.home_conditions_enable),
                position = Position.Middle,
                isToggled = draft.enabled,
                isEnabled = !saving,
                onCellClicked = { value -> onUpdate { it.copy(enabled = value) } },
                testTag = "home_conditions_enable",
            )
        }
        HomeConditionModePicker(draft.mode, draft.enabled && !saving) { mode ->
            onUpdate { it.copy(mode = mode) }
        }
        HomeConditionLiveMatch(draft, profile, status)
        ConditionGroupCards(
            draft,
            status?.network,
            saving,
            onFocusEnable = { enableFocus.requestFocus() },
            onUpdate,
        )
    }
}

/** Of what does nothing while the conditions are off. */
internal fun conditionsAlpha(enabled: Boolean): Float = if (enabled) AlphaVisible else AlphaInactive

@Composable
private fun HomeConditionModePicker(
    selected: HomeConditionMode,
    enabled: Boolean,
    onSelect: (HomeConditionMode) -> Unit,
) {
    ListGroup {
        HomeConditionMode.entries.forEach { mode ->
            val (title, subtitle) =
                when (mode) {
                    HomeConditionMode.PauseOnMatch ->
                        R.string.home_conditions_pause_mode to
                            R.string.home_conditions_pause_mode_help
                    HomeConditionMode.ConnectOnlyOnMatch ->
                        R.string.home_conditions_connect_mode to
                            R.string.home_conditions_connect_mode_help
                }
            SelectableListItem(
                position = Position.Middle,
                isSelected = selected == mode,
                isEnabled = enabled,
                reserveSelectionSlot = true,
                onClick = { onSelect(mode) },
                content = {
                    Column {
                        Text(
                            stringResource(title),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            stringResource(subtitle),
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                },
            )
        }
    }
}

@Composable
private fun HomeConditionLiveMatch(
    draft: HomeConditionsDraft,
    profile: HomeTunnel,
    status: HomeTunnelStatus?,
) {
    val network = status?.network
    val conditions = draft.conditions
    val changes = !draft.savesSameAs(HomeConditionsDraft.from(profile.conditions))
    val future =
        if (profile.enabled && draft.enabled && changes && conditions != null)
            homeFutureConditionText(
                previewConditions(conditions, network),
                profile.routeThroughMullvad,
                status?.state,
            )
        else null
    Column(
        Modifier.alpha(conditionsAlpha(draft.enabled)),
        verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
    ) {
        SectionHeading(stringResource(R.string.home_conditions_matching))
        Text(
            stringResource(R.string.home_conditions_any),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodyMedium,
        )
        OutlinedPanel(Modifier.fillMaxWidth().testTag("home_conditions_match")) {
            Column(
                Modifier.padding(Dimens.mediumPadding),
                verticalArrangement = Arrangement.spacedBy(Dimens.tinyPadding),
            ) {
                Text(currentConditionNetwork(network), style = MaterialTheme.typography.bodyLarge)
                Column(Modifier.semantics { liveRegion = LiveRegionMode.Polite }) {
                    Text(
                        homeLiveConditionText(
                            profile,
                            status?.state,
                            previewConditions(profile.conditions, network),
                        ),
                        color =
                            if (showsPause(profile, status?.state)) MaterialTheme.colorScheme.paused
                            else Color.Unspecified,
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    HomeFutureLine(future, profile.routeThroughMullvad)
                }
            }
        }
    }
}

/** It always has room for the longest of its texts, so that nothing below moves. */
@Composable
private fun HomeFutureLine(text: Int?, viaMullvad: Boolean) {
    Box {
        futureConditionTexts(viaMullvad).forEach {
            Text(
                stringResource(it),
                Modifier.alpha(AlphaInvisible).clearAndSetSemantics {},
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        text?.let { Text(stringResource(it), style = MaterialTheme.typography.bodyMedium) }
    }
}

@Composable
private fun currentConditionNetwork(network: HomeConditionNetwork?): String {
    if (network == null) return stringResource(CommonR.string.home_tunnel_waiting_for_network)
    val label =
        network.ssid?.displayText()
            ?: stringResource(
                when (network.transport) {
                    HomeConditionTransport.Wifi -> CommonR.string.home_conditions_network_wifi
                    HomeConditionTransport.Ethernet ->
                        CommonR.string.home_conditions_network_ethernet
                    HomeConditionTransport.Cellular -> CommonR.string.home_tunnel_cellular
                    HomeConditionTransport.Other -> CommonR.string.home_tunnel_this_network
                }
            )
    return network.addresses.firstOrNull()?.let {
        stringResource(R.string.home_conditions_currently_on_address, label, it)
    } ?: stringResource(R.string.home_conditions_currently_on, label)
}

@Composable
private fun homeLiveConditionText(
    profile: HomeTunnel,
    state: HomeTunnelState?,
    saved: HomeDraftPreview,
): String {
    val actual =
        stringResource(
            when {
                !profile.enabled -> R.string.home_conditions_off
                state is HomeTunnelState.PausedByCondition -> R.string.home_conditions_paused
                state is HomeTunnelState.Connected -> R.string.home_conditions_active
                state == HomeTunnelState.WaitingForNetwork ->
                    CommonR.string.home_tunnel_waiting_for_network
                state == HomeTunnelState.WaitingForMullvad ->
                    CommonR.string.home_tunnel_waiting_for_mullvad
                state == HomeTunnelState.Connecting -> R.string.home_tunnel_connecting
                state == HomeTunnelState.CarrierFailed -> R.string.home_tunnel_connection_error
                state == HomeTunnelState.CredentialsUnavailable -> R.string.home_tunnel_keys_missing
                else -> R.string.home_tunnel_status_unavailable
            }
        )
    val match =
        when (saved.match) {
            HomeDraftMatch.Match,
            HomeDraftMatch.WaitingForNetwork -> null
            HomeDraftMatch.NoMatch -> R.string.home_conditions_no_match
            HomeDraftMatch.Unknown -> CommonR.string.home_tunnel_unknown_network
        }
    return if (profile.conditions.enabled && match != null) {
        stringResource(R.string.home_conditions_status_summary, stringResource(match), actual)
    } else actual
}

/** What [homeFutureConditionText] can say about a tunnel. Only one in Mullvad waits for it. */
private fun futureConditionTexts(viaMullvad: Boolean): List<Int> =
    if (viaMullvad)
        listOf(
            R.string.home_conditions_after_pause,
            R.string.home_conditions_after_mullvad,
            R.string.home_conditions_after_connect_nested,
        )
    else listOf(R.string.home_conditions_after_pause, R.string.home_conditions_after_connect)

private fun homeFutureConditionText(
    future: HomeDraftPreview,
    viaMullvad: Boolean,
    state: HomeTunnelState?,
): Int =
    when {
        future.match == HomeDraftMatch.WaitingForNetwork ->
            CommonR.string.home_tunnel_waiting_for_network
        !future.requestsConnection -> R.string.home_conditions_after_pause
        state == HomeTunnelState.WaitingForMullvad -> R.string.home_conditions_after_mullvad
        viaMullvad -> R.string.home_conditions_after_connect_nested
        else -> R.string.home_conditions_after_connect
    }
