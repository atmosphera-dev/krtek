package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import net.mullvad.mullvadvpn.lib.model.HomeImportPreview
import net.mullvad.mullvadvpn.lib.ui.component.text.ScreenDescription
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens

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
                        title = null,
                        save = R.string.home_tunnel_save,
                        error = editor.failure?.message() ?: error,
                        canSave = editor.canConfirm && !saving,
                        canCancel = !saving,
                        onSave = { onAction(HomeTunnelAction.ConfirmImport(editor.requestId)) },
                        onCancel = onClose,
                    ) {
                        HomeReviewDetails(preview)
                        HomeRangeEditor(
                            preview.peer.allowedIps,
                            editor.routedPrefixes,
                            enabled = !saving,
                            onUpdate = { onAction(HomeTunnelAction.UpdateRoutes(it)) },
                            suggestion =
                                initialHomeRanges(preview).firstOrNull().takeIf {
                                    preview.routedPrefixes.isEmpty()
                                },
                        )
                        if (preview.ignored.isNotEmpty()) {
                            HomeDetails(
                                R.string.home_tunnel_unsupported,
                                preview.ignored.map { it.key }.distinct(),
                            )
                            ScreenDescription(
                                stringResource(R.string.home_tunnel_ignored),
                                style = MaterialTheme.typography.bodyMedium,
                            )
                        }
                        ScreenDescription(
                            stringResource(R.string.home_tunnel_saved_off),
                            style = MaterialTheme.typography.bodyMedium,
                        )
                    }
                }
            }
        is HomeTunnelEditor.Routes -> {
            HomeEditorLayout(
                modifier = modifier,
                title = null,
                save = R.string.home_tunnel_range_save,
                error = error,
                canSave = !saving,
                canCancel = !saving,
                onSave = { onAction(HomeTunnelAction.SaveRoutes) },
                onCancel = onClose,
            ) {
                HomeRangeEditor(
                    editor.installed.peer.allowedIps,
                    editor.routedPrefixes,
                    enabled = !saving,
                    onUpdate = { onAction(HomeTunnelAction.UpdateRoutes(it)) },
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
    title: Int?,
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
            title?.let { Text(stringResource(it), style = MaterialTheme.typography.titleMedium) }
            content()
        }
        Column(
            modifier = Modifier.fillMaxWidth().padding(vertical = Dimens.smallPadding),
            verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            if (title != null) HorizontalDivider()
            error?.let { Text(stringResource(it), color = MaterialTheme.colorScheme.error) }
            PrimaryButton(
                modifier = Modifier.testTag("home_tunnel_save"),
                text = stringResource(save),
                colors = policyButtonColors(),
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
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        ListGroup {
            HomeDetails(R.string.home_tunnel_endpoint, listOf("$host:${peer.endpointPort}"))
            HomeDetails(R.string.home_tunnel_addresses, preview.network.addresses)
        }
        ScreenDescription(
            stringResource(R.string.home_tunnel_keys_hidden),
            Modifier.padding(horizontal = Dimens.mediumPadding),
            style = MaterialTheme.typography.bodyMedium,
        )
    }
    Column(
        Modifier.padding(top = Dimens.smallPadding, bottom = Dimens.mediumPadding),
        verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
    ) {
        ListGroup {
            HomeDetails(
                R.string.home_tunnel_imported_dns,
                preview.network.dnsServers + preview.network.dnsSearch,
            )
        }
        ScreenDescription(
            stringResource(R.string.home_tunnel_imported_dns_help),
            Modifier.padding(horizontal = Dimens.mediumPadding),
            style = MaterialTheme.typography.bodyMedium,
        )
    }
}

@Composable
internal fun policyButtonColors() =
    ButtonDefaults.buttonColors(
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
        contentColor = MaterialTheme.colorScheme.onSurface,
    )

@Composable
internal fun HomeDetails(label: Int, values: List<String>) {
    MullvadListItem(position = Position.Middle) {
        Row(
            Modifier.fillMaxWidth()
                .padding(
                    end = Dimens.mediumPadding,
                    top = Dimens.smallPadding,
                    bottom = Dimens.smallPadding,
                ),
            horizontalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                stringResource(label),
                Modifier.weight(1f),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Column(Modifier.weight(1f), horizontalAlignment = Alignment.End) {
                val displayed = values.ifEmpty { listOf(stringResource(R.string.home_tunnel_none)) }
                displayed.forEach { Text(it, style = MaterialTheme.typography.bodyMedium) }
            }
        }
    }
}
