package net.mullvad.mullvadvpn.feature.lansharing.impl

import android.Manifest
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.QrCodeScanner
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
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import java.time.Duration
import java.time.Instant
import kotlinx.coroutines.delay
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.ui.component.MullvadModalBottomSheet
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SwitchListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListItemDefaults
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens

@Composable
internal fun HomeTunnelSection(
    state: LocalNetworkSharingUiState,
    onAction: (HomeTunnelAction) -> Unit,
) {
    val profile = state.policy.homeTunnels.singleOrNull()
    if (profile == null && !state.policyEditable) return
    HorizontalDivider()
    Text(stringResource(R.string.home_tunnel_title), style = MaterialTheme.typography.titleMedium)
    if (profile == null) {
        AddHomeTunnel { mode -> onAction(HomeTunnelAction.BeginImport(mode)) }
    } else {
        SwitchListItem(
            testTag = "home_tunnel_enabled",
            title = stringResource(R.string.home_tunnel_enable),
            isToggled = profile.enabled,
            isEnabled = state.policyEditable,
            onCellClicked = { onAction(HomeTunnelAction.Enabled(profile, it)) },
        )
        HomeStatusLine(profile, state.homeTunnelStatus?.state)
        HomeDetails(R.string.home_tunnel_routed_ranges, profile.routedPrefixes)
        HomeBodyText(R.string.home_tunnel_scope)
        PrimaryTextButton(
            modifier = Modifier.testTag("home_tunnel_edit"),
            text = stringResource(R.string.local_access_edit),
            isEnabled = state.policyEditable,
            onClick = { onAction(HomeTunnelAction.EditRoutes(profile)) },
        )
        HomeDeleteButton(state.policy, state.policyEditable && !state.saving) {
            onAction(HomeTunnelAction.Delete(it))
        }
    }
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
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun AddHomeTunnel(onSelect: (HomeImportMode) -> Unit) {
    var showMethods by remember { mutableStateOf(false) }
    val requestCamera =
        rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            if (granted) onSelect(HomeImportMode.Scan)
        }
    PrimaryButton(
        modifier = Modifier.testTag("home_tunnel_add"),
        text = stringResource(R.string.home_tunnel_add),
        onClick = { showMethods = true },
    )
    if (showMethods) {
        MullvadModalBottomSheet(onDismissRequest = { showMethods = false }) {
            Text(
                stringResource(R.string.home_tunnel_add),
                style = MaterialTheme.typography.titleMedium,
                modifier =
                    Modifier.padding(
                        horizontal = Dimens.sideMarginNew,
                        vertical = Dimens.smallPadding,
                    ),
            )
            HomeImportMethod(R.string.home_tunnel_paste, Icons.Rounded.ContentPaste) {
                showMethods = false
                onSelect(HomeImportMode.Paste)
            }
            HomeImportMethod(R.string.home_tunnel_document, Icons.Rounded.Description) {
                showMethods = false
                onSelect(HomeImportMode.Document)
            }
            HomeImportMethod(R.string.home_tunnel_scan, Icons.Rounded.QrCodeScanner) {
                showMethods = false
                requestCamera.launch(Manifest.permission.CAMERA)
            }
            HomeImportMethod(R.string.home_tunnel_manual, Icons.Rounded.Edit) {
                showMethods = false
                onSelect(HomeImportMode.Manual)
            }
        }
    }
}

@Composable
private fun HomeImportMethod(label: Int, icon: ImageVector, onClick: () -> Unit) {
    MullvadListItem(
        position = Position.Middle,
        colors =
            ListItemDefaults.colors(
                containerColorParent = MaterialTheme.colorScheme.secondaryContainer
            ),
        leadingContent = { Icon(icon, contentDescription = null) },
        onClick = onClick,
    ) {
        Text(stringResource(label), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun HomeStatusLine(profile: HomeTunnel, state: HomeTunnelState?) {
    val text =
        when {
            !profile.enabled -> stringResource(R.string.home_tunnel_off)
            state is HomeTunnelState.Connected -> handshakeText(state.lastHandshake)
            state is HomeTunnelState.Connecting -> stringResource(R.string.home_tunnel_connecting)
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
    )
}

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

@Composable
internal fun HomeBodyText(label: Int, modifier: Modifier = Modifier) {
    Text(stringResource(label), modifier = modifier, style = MaterialTheme.typography.bodyMedium)
}

@Composable
internal fun HomeDetails(label: Int, values: List<String>) {
    Text(stringResource(label), style = MaterialTheme.typography.titleSmall)
    if (values.isEmpty()) HomeBodyText(R.string.home_tunnel_none)
    values.forEach { Text(it, style = MaterialTheme.typography.bodyMedium) }
}
