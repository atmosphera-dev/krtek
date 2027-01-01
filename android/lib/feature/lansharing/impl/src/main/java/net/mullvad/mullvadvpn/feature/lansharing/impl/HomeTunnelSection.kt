package net.mullvad.mullvadvpn.feature.lansharing.impl

import android.Manifest
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.Storage
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import java.time.Duration
import java.time.Instant
import kotlinx.coroutines.delay
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.HomeTunnelStatus
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.UnprotectedReason
import net.mullvad.mullvadvpn.lib.model.canBeSwitched
import net.mullvad.mullvadvpn.lib.model.usesWifiNames
import net.mullvad.mullvadvpn.lib.ui.component.MullvadModalBottomSheet
import net.mullvad.mullvadvpn.lib.ui.component.homePauseStatus
import net.mullvad.mullvadvpn.lib.ui.component.listitem.IconListItem
import net.mullvad.mullvadvpn.lib.ui.component.listitem.NavigationListItem
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SwitchListItem
import net.mullvad.mullvadvpn.lib.ui.component.message
import net.mullvad.mullvadvpn.lib.ui.component.text.ScreenDescription
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.resource.R as CommonR
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.paused
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive

@Composable
internal fun HomeTunnelSection(
    state: LocalNetworkSharingUiState,
    onAction: (HomeTunnelAction) -> Unit,
    onSplitDns: () -> Unit,
    locationMissing: Boolean,
    onRequestLocation: () -> Unit,
) {
    val profile = state.policy.homeTunnels.singleOrNull()
    if (profile == null && !state.policyEditable) return
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.mediumPadding)) {
        if (profile == null) {
            ScreenDescription(
                stringResource(R.string.home_tunnel_empty),
                style = MaterialTheme.typography.bodyMedium,
            )
            HomeImportPicker(onSelect = { mode -> onAction(HomeTunnelAction.BeginImport(mode)) }) {
                open ->
                PrimaryButton(
                    modifier = Modifier.testTag("home_tunnel_add"),
                    text = stringResource(CommonR.string.home_tunnel_add),
                    colors = policyButtonColors(),
                    onClick = open,
                )
            }
        } else {
            HomeTunnelControls(profile, state, onAction, onSplitDns) {
                HomeConditionsRow(
                    profile,
                    state.homeTunnelStatus,
                    state.policyEditable && !state.saving,
                    locationMissing && profile.usesWifiNames,
                    onRequestLocation,
                ) {
                    onAction(HomeTunnelAction.EditConditions(profile))
                }
            }
        }
    }
}

@Composable
private fun HomeTunnelControls(
    profile: HomeTunnel,
    state: LocalNetworkSharingUiState,
    onAction: (HomeTunnelAction) -> Unit,
    onSplitDns: () -> Unit,
    conditions: @Composable () -> Unit,
) {
    SwitchListItem(
        testTag = "home_tunnel_enabled",
        title = stringResource(R.string.home_tunnel_enable),
        isToggled = profile.enabled,
        isEnabled = state.policyEditable && profile.canBeSwitched(state.homeTunnelStatus?.state),
        onCellClicked = { onAction(HomeTunnelAction.Enabled(profile, it)) },
        subtitle = { HomeStatusLine(profile, state.homeTunnelStatus, state.status?.unprotected) },
    )
    SwitchListItem(
        testTag = "home_tunnel_route_through_mullvad",
        title = stringResource(R.string.home_tunnel_route_through_mullvad),
        isToggled = profile.routeThroughMullvad,
        isEnabled = state.policyEditable,
        onCellClicked = { onAction(HomeTunnelAction.RouteThroughMullvad(state.policy, it)) },
        wholeRowToggle = true,
        subtitle = {
            Text(
                stringResource(R.string.home_tunnel_route_through_mullvad_description),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        },
    )
    conditions()
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        ListGroup {
            HomeProtocolDetails(amneziaWg = profile.amnezia != null)
            HomeDetails(CommonR.string.home_tunnel_routed_ranges, profile.routedPrefixes)
            NavigationListItem(
                title = stringResource(R.string.split_dns_title),
                leadingIcon = Icons.Rounded.Storage,
                position = Position.Middle,
                trailingValue = stringResource(splitDnsRowState(state)),
                testTag = "home_tunnel_split_dns",
                onClick = onSplitDns,
            )
        }
        ScreenDescription(
            stringResource(tunnelScope(state.status?.unprotected)),
            Modifier.padding(horizontal = Dimens.mediumPadding),
            style = MaterialTheme.typography.bodyMedium,
        )
    }
    Row(horizontalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        PrimaryTextButton(
            modifier = Modifier.testTag("home_tunnel_edit"),
            text = stringResource(R.string.local_access_edit),
            leadingIcon = { Icon(Icons.Rounded.Edit, contentDescription = null) },
            isEnabled = state.policyEditable,
            onClick = { onAction(HomeTunnelAction.EditRoutes(profile)) },
        )
        HomeDeleteButton(state.policy, state.policyEditable && !state.saving) {
            onAction(HomeTunnelAction.Delete(it))
        }
    }
}

@Composable
private fun HomeConditionsRow(
    profile: HomeTunnel,
    status: HomeTunnelStatus?,
    enabled: Boolean,
    locationMissing: Boolean,
    onRequestLocation: () -> Unit,
    onEdit: () -> Unit,
) {
    val paused =
        (status?.state as? HomeTunnelState.PausedByCondition)?.takeIf {
            profile.enabled && profile.conditions.enabled
        }
    val count = profile.conditions.groups.size
    val conditions = pluralStringResource(R.plurals.home_conditions_count, count, count)
    val value =
        when {
            !profile.conditions.enabled -> stringResource(R.string.home_tunnel_off)
            // The title needs the room beside the warning.
            locationMissing -> null
            !profile.enabled -> stringResource(R.string.home_conditions_off)
            paused != null -> null
            status?.state is HomeTunnelState.Connected ->
                stringResource(R.string.home_conditions_row_active, conditions)
            else -> conditions
        }
    ListGroup {
        NavigationListItem(
            position = Position.Middle,
            title = stringResource(R.string.home_conditions_row),
            subtitle =
                if (locationMissing) stringResource(R.string.home_conditions_location_missing)
                else paused?.let { homePauseStatus(it.reason, status.network) },
            subtitleColor =
                if (locationMissing) MaterialTheme.colorScheme.onSurfaceVariant
                else MaterialTheme.colorScheme.paused,
            showWarning = locationMissing,
            trailingValue = value,
            isRowEnabled = enabled,
            onClick = onEdit,
            testTag = "home_conditions_open",
        )
    }
    if (locationMissing) {
        PrimaryTextButton(
            modifier = Modifier.testTag("home_conditions_allow_location"),
            text = stringResource(R.string.local_access_retry),
            isEnabled = enabled,
            onClick = onRequestLocation,
        )
    }
}

internal fun splitDnsRowState(state: LocalNetworkSharingUiState): Int =
    when {
        !state.policyReadable || state.splitDnsRepairable -> R.string.split_dns_needs_attention
        state.policy.splitDns.enabled -> CommonR.string.on
        else -> CommonR.string.off
    }

@Composable
private fun HomeDeleteButton(
    policy: LocalNetworkAccess,
    enabled: Boolean,
    onDelete: (LocalNetworkAccess) -> Unit,
) {
    var confirming by remember(policy, enabled) { mutableStateOf(false) }
    PrimaryTextButton(
        modifier = Modifier.testTag("home_tunnel_delete"),
        text = stringResource(R.string.local_access_delete),
        leadingIcon = { Icon(Icons.Rounded.Delete, contentDescription = null) },
        isEnabled = enabled,
        onClick = { confirming = true },
    )
    if (confirming) {
        LocalPolicyConfirmation(
            title = R.string.home_tunnel_delete_title,
            description = stringResource(R.string.home_tunnel_delete_description),
            confirm = R.string.local_access_delete,
            onConfirm = {
                confirming = false
                onDelete(policy)
            },
            onCancel = { confirming = false },
            destructive = true,
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun HomeImportPicker(
    onSelect: (HomeImportMode) -> Unit,
    trigger: @Composable (open: () -> Unit) -> Unit,
) {
    var showMethods by remember { mutableStateOf(false) }
    val requestCamera =
        rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            if (granted) onSelect(HomeImportMode.Scan)
        }
    trigger { showMethods = true }
    if (showMethods) {
        MullvadModalBottomSheet(
            backgroundColor = MaterialTheme.colorScheme.surfaceContainerHighest,
            onBackgroundColor = MaterialTheme.colorScheme.onSurfaceVariant,
            onDismissRequest = { showMethods = false },
        ) {
            Text(
                stringResource(CommonR.string.home_tunnel_add),
                style = MaterialTheme.typography.titleLarge,
                modifier =
                    Modifier.padding(
                        horizontal = Dimens.sideMarginNew,
                        vertical = Dimens.smallPadding,
                    ),
            )
            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
            HomeImportMethods.forEach { (label, icon, mode) ->
                IconListItem(
                    modifier = Modifier.fillMaxWidth(),
                    title = stringResource(label),
                    singeLine = false,
                    leadingIcon = icon,
                    position = Position.Middle,
                    leadingIconTint = MaterialTheme.colorScheme.positive,
                    onClick = {
                        showMethods = false
                        if (mode == HomeImportMode.Scan) {
                            requestCamera.launch(Manifest.permission.CAMERA)
                        } else {
                            onSelect(mode)
                        }
                    },
                )
            }
        }
    }
}

private val HomeImportMethods =
    listOf(
        Triple(R.string.home_tunnel_paste, Icons.Rounded.ContentPaste, HomeImportMode.Paste),
        Triple(R.string.home_tunnel_document, Icons.Rounded.Description, HomeImportMode.Document),
        Triple(R.string.home_tunnel_scan, Icons.Rounded.QrCodeScanner, HomeImportMode.Scan),
        Triple(R.string.home_tunnel_manual, Icons.Rounded.Edit, HomeImportMode.Manual),
    )

@Composable
private fun HomeStatusLine(
    profile: HomeTunnel,
    status: HomeTunnelStatus?,
    unprotected: UnprotectedReason?,
) {
    val state = status?.state
    val network = status?.network
    val text =
        when {
            !profile.enabled -> stringResource(offStatus(state))
            unprotected != null -> stringResource(CommonR.string.ranges_unprotected_status)
            state is HomeTunnelState.Connected -> handshakeText(state.lastHandshake)
            state is HomeTunnelState.Connecting -> stringResource(R.string.home_tunnel_connecting)
            state is HomeTunnelState.WaitingForMullvad ->
                stringResource(CommonR.string.home_tunnel_waiting_for_mullvad)
            state is HomeTunnelState.WaitingForNetwork ->
                stringResource(CommonR.string.home_tunnel_waiting_for_network)
            state is HomeTunnelState.PausedByCondition -> homePauseStatus(state.reason, network)
            state is HomeTunnelState.CarrierFailed ->
                stringResource(R.string.home_tunnel_connection_error)
            state is HomeTunnelState.CredentialsUnavailable ->
                stringResource(R.string.home_tunnel_keys_missing)
            else -> stringResource(R.string.home_tunnel_status_unavailable)
        }
    Text(
        text,
        modifier = Modifier.testTag("home_tunnel_status"),
        style = MaterialTheme.typography.bodyMedium,
        color =
            if (profile.enabled && unprotected != null) MaterialTheme.colorScheme.error
            else if (showsPause(profile, state)) MaterialTheme.colorScheme.paused
            else MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

/** A tunnel that has to be imported again says so while it is off, too. */
internal fun offStatus(state: HomeTunnelState?): Int =
    if (state == HomeTunnelState.CredentialsUnavailable) R.string.home_tunnel_keys_missing
    else R.string.home_tunnel_off

/** The ranges are only blocked while this app has the VPN. */
internal fun tunnelScope(unprotected: UnprotectedReason?): Int =
    unprotected?.message() ?: R.string.home_tunnel_scope

internal fun showsPause(profile: HomeTunnel, state: HomeTunnelState?): Boolean =
    profile.enabled && state is HomeTunnelState.PausedByCondition

@Composable
private fun handshakeText(lastHandshake: Instant): String {
    val elapsed by
        androidx.compose.runtime.key(lastHandshake) {
            produceState(Duration.between(lastHandshake, Instant.now()), lastHandshake) {
                while (true) {
                    value = Duration.between(lastHandshake, Instant.now())
                    delay(1000L)
                }
            }
        }
    val hours = elapsed.toHours()
    val minutes = elapsed.toMinutes()
    return when {
        hours > 0 -> stringResource(R.string.home_tunnel_handshake_hours, hours)
        minutes > 0 -> stringResource(R.string.home_tunnel_handshake_minutes, minutes)
        else ->
            stringResource(R.string.home_tunnel_handshake_seconds, elapsed.seconds.coerceAtLeast(0))
    }
}
