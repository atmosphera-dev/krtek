package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import net.mullvad.mullvadvpn.lib.model.HomeImportPreview
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaInactive

@Composable
internal fun HomeTunnelEditorPane(
    editor: HomeTunnelEditor,
    saving: Boolean,
    error: Int?,
    onAction: (HomeTunnelAction) -> Unit,
    onClose: () -> Unit,
    modifier: Modifier,
) {
    when (editor) {
        is HomeTunnelEditor.Import ->
            key(editor.requestId) {
                val preview = editor.preview
                if (preview == null) {
                    HomeImportInput(editor, onAction, onClose, modifier)
                } else {
                    HomeEditorLayout(
                        modifier = modifier,
                        title = R.string.home_tunnel_review,
                        save = R.string.home_tunnel_save,
                        error = editor.failure?.message() ?: error,
                        canSave = editor.canConfirm && !saving,
                        canCancel = !saving,
                        onSave = { onAction(HomeTunnelAction.ConfirmImport(editor.requestId)) },
                        onCancel = onClose,
                    ) {
                        HomeReviewDetails(preview)
                        HomeRouteChoices(
                            preview.peer.allowedIps,
                            editor.routedPrefixes,
                            saving,
                            onAction,
                        )
                        if (preview.ignored.isNotEmpty()) {
                            HomeDetails(
                                R.string.home_tunnel_unsupported,
                                preview.ignored.map { it.key }.distinct(),
                            )
                            HomeBodyText(R.string.home_tunnel_ignored)
                        }
                        HomeBodyText(R.string.home_tunnel_saved_off)
                    }
                }
            }
        is HomeTunnelEditor.Routes -> {
            HomeEditorLayout(
                modifier = modifier,
                title = R.string.home_tunnel_edit_ranges,
                save = R.string.local_access_save,
                error = error,
                canSave = !saving,
                canCancel = !saving,
                onSave = { onAction(HomeTunnelAction.SaveRoutes) },
                onCancel = onClose,
            ) {
                HomeRouteChoices(
                    editor.installed.peer.allowedIps,
                    editor.routedPrefixes,
                    saving,
                    onAction,
                )
            }
            if (editor.confirmDiscard) {
                LocalPolicyConfirmation(
                    title = R.string.local_access_discard_title,
                    confirm = R.string.local_access_discard,
                    cancel = R.string.local_access_keep_editing,
                    onConfirm = { onAction(HomeTunnelAction.DiscardRoutes) },
                    onCancel = { onAction(HomeTunnelAction.KeepRoutes) },
                )
            }
        }
    }
}

@Composable
internal fun HomeEditorLayout(
    modifier: Modifier,
    title: Int,
    save: Int,
    error: Int?,
    canSave: Boolean,
    canCancel: Boolean,
    onSave: () -> Unit,
    onCancel: () -> Unit,
    content: @Composable () -> Unit,
) {
    Column(modifier.fillMaxWidth().padding(horizontal = Dimens.sideMarginNew)) {
        Column(
            modifier =
                Modifier.weight(1f)
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState())
                    .padding(vertical = Dimens.smallPadding),
            verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
        ) {
            Text(stringResource(title), style = MaterialTheme.typography.titleMedium)
            content()
        }
        Column(
            modifier = Modifier.fillMaxWidth().padding(vertical = Dimens.smallPadding),
            verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            HorizontalDivider()
            error?.let { Text(stringResource(it), color = MaterialTheme.colorScheme.error) }
            PrimaryButton(
                modifier = Modifier.testTag("home_tunnel_save"),
                text = stringResource(save),
                isEnabled = canSave,
                onClick = onSave,
            )
            PrimaryTextButton(
                modifier = Modifier.testTag("home_tunnel_cancel"),
                text = stringResource(android.R.string.cancel),
                isEnabled = canCancel,
                onClick = onCancel,
            )
        }
    }
}

@Composable
private fun HomeReviewDetails(preview: HomeImportPreview) {
    val peer = preview.peer
    val host =
        if (':' in peer.endpointHost && !peer.endpointHost.startsWith('[')) {
            "[${peer.endpointHost}]"
        } else peer.endpointHost
    HomeDetails(R.string.home_tunnel_endpoint, listOf("$host:${peer.endpointPort}"))
    HomeDetails(R.string.home_tunnel_addresses, preview.network.addresses)
    HomeBodyText(R.string.home_tunnel_keys_hidden)
    HomeDetails(
        R.string.home_tunnel_imported_dns,
        preview.network.dnsServers + preview.network.dnsSearch,
    )
    HomeBodyText(R.string.home_tunnel_imported_dns_help)
}

@Composable
private fun HomeRouteChoices(
    allowedIps: List<String>,
    selected: List<String>,
    saving: Boolean,
    onAction: (HomeTunnelAction) -> Unit,
) {
    Text(
        stringResource(R.string.home_tunnel_route_choices),
        style = MaterialTheme.typography.titleSmall,
    )
    Column {
        allowedIps.forEach { prefix ->
            val available = !prefix.endsWith("/0")
            HomeRouteChoice(prefix, available && prefix in selected, available && !saving) { checked
                ->
                val next = if (checked) selected + prefix else selected - prefix
                onAction(HomeTunnelAction.UpdateRoutes(next))
            }
        }
    }
    if (allowedIps.any { it.endsWith("/0") }) HomeBodyText(R.string.home_tunnel_default_routes)
}

@Composable
private fun HomeRouteChoice(
    prefix: String,
    checked: Boolean,
    enabled: Boolean,
    onChange: (Boolean) -> Unit,
) {
    Row(
        Modifier.fillMaxWidth()
            .minimumInteractiveComponentSize()
            .testTag("home_tunnel_route_$prefix")
            .toggleable(
                value = checked,
                enabled = enabled,
                role = Role.Checkbox,
                onValueChange = onChange,
            ),
        horizontalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Checkbox(checked = checked, enabled = enabled, onCheckedChange = null)
        Text(
            prefix,
            style = MaterialTheme.typography.bodyMedium,
            color =
                MaterialTheme.colorScheme.onSurface.let {
                    if (enabled) it else it.copy(alpha = AlphaInactive)
                },
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
