package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import net.mullvad.mullvadvpn.lib.model.HomeConditionMode
import net.mullvad.mullvadvpn.lib.model.HomeConditionNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionTransport
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.HomeTunnelStatus
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SelectableListItem
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SwitchListItem
import net.mullvad.mullvadvpn.lib.ui.component.textfield.CustomTextField
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.OutlinedPanel
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.SectionHeading
import net.mullvad.mullvadvpn.lib.ui.resource.R as CommonR
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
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
        HomeConditionsForm(
            draft,
            profile,
            state.homeTunnelStatus,
            !state.saving,
            onUpdate,
        ) {
            if (draft.conditions.ssids.isNotEmpty() && locationMissing) {
                Text(stringResource(R.string.home_conditions_allow_location))
                PrimaryTextButton(
                    text = stringResource(R.string.home_conditions_allow),
                    isEnabled = !state.saving,
                    onClick = onRequestLocation,
                )
            }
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
    enabled: Boolean,
    onUpdate: ((HomeConditionsDraft) -> HomeConditionsDraft) -> Unit,
    locationAction: @Composable () -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.sectionSpacing)) {
        ListGroup {
            SwitchListItem(
                title = stringResource(R.string.home_conditions_enable),
                position = Position.Middle,
                isToggled = draft.conditions.enabled,
                isEnabled = enabled,
                onCellClicked = { value ->
                    onUpdate { it.copy(conditions = it.conditions.copy(enabled = value)) }
                },
                testTag = "home_conditions_enable",
            )
        }
        if (draft.conditions.enabled) {
            HomeConditionModePicker(draft.conditions.mode, enabled) { mode ->
                onUpdate { it.copy(conditions = it.conditions.copy(mode = mode)) }
            }
            HomeConditionLiveMatch(draft, profile, status)
            HomeSsidConditions(draft, status?.network, enabled, onUpdate, locationAction)
            HomeCidrConditions(draft, status?.network, enabled, onUpdate)
        }
    }
}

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
    val saved = evaluateDraftPreview(HomeConditionsDraft(profile.conditions), network)
    val future = evaluateDraftPreview(draft, network)
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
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
                        homeLiveConditionText(profile, status?.state, saved),
                        color =
                            if (showsPause(profile, status?.state)) MaterialTheme.colorScheme.paused
                            else Color.Unspecified,
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    if (
                        profile.enabled &&
                            draft.conditions != profile.conditions &&
                            draft.saveProblem == null
                    ) {
                        Text(
                            homeFutureConditionText(
                                future,
                                profile.routeThroughMullvad,
                                status?.state,
                            ),
                            style = MaterialTheme.typography.bodyMedium,
                        )
                    }
                }
            }
        }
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

@Composable
private fun homeFutureConditionText(
    future: HomeDraftPreview,
    viaMullvad: Boolean,
    state: HomeTunnelState?,
): String =
    stringResource(
        when {
            future.match == HomeDraftMatch.WaitingForNetwork ->
                CommonR.string.home_tunnel_waiting_for_network
            !future.requestsConnection -> R.string.home_conditions_after_pause
            state == HomeTunnelState.WaitingForMullvad -> R.string.home_conditions_after_mullvad
            viaMullvad -> R.string.home_conditions_after_connect_nested
            else -> R.string.home_conditions_after_connect
        }
    )

@Composable
private fun HomeSsidConditions(
    draft: HomeConditionsDraft,
    network: HomeConditionNetwork?,
    enabled: Boolean,
    onUpdate: ((HomeConditionsDraft) -> HomeConditionsDraft) -> Unit,
    locationAction: @Composable () -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        SectionHeading(stringResource(R.string.home_conditions_wifi))
        val entries = draft.conditions.ssids
        ConditionRows(entries.map { it.displayText() }, enabled) { index ->
            onUpdate {
                it.copy(
                    conditions = it.conditions.copy(ssids = it.conditions.ssids - entries[index]),
                    ssidError = null,
                )
            }
        }
        ConditionEntry(
            draft.ssidText,
            R.string.home_conditions_wifi_name,
            KeyboardType.Text,
            draft.ssidError,
            enabled,
            tag = "home_conditions_ssid",
            onInput = { value -> onUpdate { it.copy(ssidText = value, ssidError = null) } },
            onAdd = { onUpdate { it.addSsid() } },
        )
        network?.ssid?.let { ssid ->
            PrimaryTextButton(
                text = stringResource(R.string.home_conditions_current_wifi, ssid.displayText()),
                isEnabled = enabled,
                onClick = { onUpdate { it.addSsid(ssid).copy(ssidText = it.ssidText) } },
            )
        }
        locationAction()
    }
}

@Composable
private fun HomeCidrConditions(
    draft: HomeConditionsDraft,
    network: HomeConditionNetwork?,
    enabled: Boolean,
    onUpdate: ((HomeConditionsDraft) -> HomeConditionsDraft) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        SectionHeading(stringResource(R.string.home_conditions_ranges))
        val entries = draft.conditions.cidrs
        ConditionRows(entries, enabled) { index ->
            onUpdate {
                it.copy(
                    conditions = it.conditions.copy(cidrs = it.conditions.cidrs - entries[index]),
                    cidrError = null,
                )
            }
        }
        ConditionEntry(
            draft.cidrText,
            R.string.home_conditions_range,
            KeyboardType.Uri,
            draft.cidrError,
            enabled,
            tag = "home_conditions_cidr",
            placeholder = R.string.home_tunnel_range_example,
            onInput = { value -> onUpdate { it.copy(cidrText = value, cidrError = null) } },
            onAdd = { onUpdate { it.addCidr() } },
        )
        currentWifiSubnet(network)?.let { cidr ->
            PrimaryTextButton(
                text = stringResource(R.string.home_conditions_current_subnet, cidr),
                isEnabled = enabled,
                onClick = { onUpdate { it.addCidr(cidr).copy(cidrText = it.cidrText) } },
            )
        }
    }
}

@Composable
private fun ConditionRows(entries: List<String>, enabled: Boolean, onRemove: (Int) -> Unit) {
    if (entries.isEmpty()) return
    ListGroup {
        entries.forEachIndexed { index, entry ->
            MullvadListItem(
                position = Position.Middle,
                trailingContent = {
                    IconButton(onClick = { onRemove(index) }, enabled = enabled) {
                        Icon(
                            Icons.Rounded.Close,
                            stringResource(R.string.home_conditions_remove, entry),
                        )
                    }
                },
                content = { Text(entry, style = MaterialTheme.typography.bodyLarge) },
            )
        }
    }
}

@Composable
private fun ConditionEntry(
    text: String,
    label: Int,
    keyboard: KeyboardType,
    error: Int?,
    enabled: Boolean,
    tag: String,
    placeholder: Int? = null,
    onInput: (String) -> Unit,
    onAdd: () -> Unit,
) {
    val hint = placeholder?.let { stringResource(it) }
    val errorText = error?.let { stringResource(it) }
    Row(
        horizontalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
        verticalAlignment = Alignment.Top,
    ) {
        CustomTextField(
            value = text,
            modifier = Modifier.weight(1f).testTag("${tag}_input"),
            isEnabled = enabled,
            keyboardType = keyboard,
            labelText = stringResource(label),
            placeholder = hint?.let { { Text(it) } },
            isValidValue = error == null,
            isDigitsOnlyAllowed = false,
            supportingText = errorText?.let { { Text(it) } },
            onValueChanged = onInput,
            onSubmit = { onAdd() },
        )
        PrimaryTextButton(
            modifier = Modifier.testTag("${tag}_add"),
            text = stringResource(R.string.home_conditions_add),
            isEnabled = enabled,
            onClick = onAdd,
        )
    }
}
