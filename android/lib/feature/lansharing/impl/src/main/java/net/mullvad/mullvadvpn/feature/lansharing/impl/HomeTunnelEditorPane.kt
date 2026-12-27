package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ButtonDefaults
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
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.SplitDnsPolicy
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SwitchListItem
import net.mullvad.mullvadvpn.lib.ui.component.text.ScreenDescription
import net.mullvad.mullvadvpn.lib.ui.designsystem.ActionFooter
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.resource.R as CommonR
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens

@Composable
internal fun HomeTunnelEditorPane(
    editor: HomeTunnelEditor,
    state: LocalNetworkSharingUiState,
    onAction: (HomeTunnelAction) -> Unit,
    onClose: () -> Unit,
    modifier: Modifier,
    locationMissing: Boolean,
    onRequestLocation: () -> Unit,
) {
    val saving = state.saving
    val error = state.error
    val policy = state.policy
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
                        error =
                            (editor.failure?.let { R.string.home_tunnel_save_settings_failed }
                                    ?: error)
                                ?.let { stringResource(it) },
                        canSave = canSaveHomeImport(editor, policy),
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
                        HomeImportSplitDns(editor, policy, !saving, onAction)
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
        is HomeTunnelEditor.Routes ->
            HomeRoutesEditorPane(editor, saving, error, onAction, onClose, modifier)
        is HomeTunnelEditor.Conditions ->
            AutoSwitchWireGuardScreen(
                editor,
                state,
                locationMissing,
                onRequestLocation,
                onAction,
                onClose,
                modifier,
            )
    }
}

@Composable
private fun HomeRoutesEditorPane(
    editor: HomeTunnelEditor.Routes,
    saving: Boolean,
    error: Int?,
    onAction: (HomeTunnelAction) -> Unit,
    onClose: () -> Unit,
    modifier: Modifier,
) {
    HomeEditorLayout(
        modifier = modifier,
        title = null,
        save = R.string.home_tunnel_range_save,
        error = error?.let { stringResource(it) },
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
            destructive = true,
        )
    }
}

internal fun canSaveHomeImport(
    editor: HomeTunnelEditor.Import,
    policy: LocalNetworkAccess,
): Boolean {
    val preview = editor.preview ?: return false
    return editor.canConfirm &&
        homeRangeProblem(editor.routedPrefixes, policy.rules.flatMap { it.cidrs }) == null &&
        (!editor.useSplitDns ||
            policy.supportsSplitDnsPathModes &&
                editor.splitDns?.inlinePolicy(policy.rules, SplitDnsTunnel.from(preview)) != null)
}

@Composable
private fun HomeImportSplitDns(
    editor: HomeTunnelEditor.Import,
    policy: LocalNetworkAccess,
    enabled: Boolean,
    onAction: (HomeTunnelAction) -> Unit,
) {
    val preview = editor.preview?.takeIf { policy.supportsSplitDnsPathModes } ?: return
    ListGroup {
        SwitchListItem(
            title = stringResource(R.string.home_tunnel_use_split_dns),
            position = Position.Middle,
            isToggled = editor.useSplitDns,
            isEnabled = enabled,
            testTag = "home_tunnel_use_split_dns",
            onCellClicked = { onAction(HomeTunnelAction.UseSplitDns(editor.requestId, it)) },
        )
    }
    val draft = editor.splitDns?.takeIf { editor.useSplitDns } ?: return
    if (policy.splitDns != SplitDnsPolicy()) {
        ScreenDescription(
            stringResource(R.string.home_tunnel_update_split_dns),
            style = MaterialTheme.typography.bodyMedium,
        )
    }
    SplitDnsEditorControls(
        draft = draft,
        rules = policy.rules,
        tunnel = SplitDnsTunnel.from(preview),
        options =
            splitDnsPaths(hasTunnel = true, hasLocal = policy.rules.isNotEmpty(), importing = true),
        enabled = enabled,
        turnsOn = true,
        onUpdate = { onAction(HomeTunnelAction.EditSplitDns(editor.requestId, it)) },
    )
}

@Composable
internal fun HomeEditorLayout(
    modifier: Modifier,
    title: Int?,
    save: Int,
    error: String?,
    canSave: Boolean,
    canCancel: Boolean,
    onSave: () -> Unit,
    onCancel: () -> Unit,
    content: @Composable () -> Unit,
) {
    Column(modifier.fillMaxWidth()) {
        Column(
            modifier =
                Modifier.weight(1f)
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = Dimens.sideMarginNew, vertical = Dimens.smallPadding),
            verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
        ) {
            title?.let { Text(stringResource(it), style = MaterialTheme.typography.titleMedium) }
            content()
        }
        ActionFooter(
            confirmText = stringResource(save),
            cancelText = stringResource(android.R.string.cancel),
            canConfirm = canSave,
            busy = !canCancel,
            onConfirm = onSave,
            onCancel = onCancel,
            error = error,
            confirmModifier = Modifier.testTag("home_tunnel_save"),
            cancelModifier = Modifier.testTag("home_tunnel_cancel"),
        )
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
            HomeProtocolDetails(preview.amneziaWg)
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
    HomeDetailsRow(label) {
        Column(Modifier.weight(1f), horizontalAlignment = Alignment.End) {
            val displayed = values.ifEmpty { listOf(stringResource(R.string.home_tunnel_none)) }
            displayed.forEach { Text(it, style = MaterialTheme.typography.bodyMedium) }
        }
    }
}

/** The name of the protocol is one word, so it keeps its width and the label gives way. */
@Composable
internal fun HomeProtocolDetails(amneziaWg: Boolean) {
    HomeDetailsRow(R.string.home_tunnel_protocol) {
        Text(
            stringResource(protocolName(amneziaWg)),
            maxLines = 1,
            style = MaterialTheme.typography.bodyMedium,
        )
    }
}

internal fun protocolName(amneziaWg: Boolean): Int =
    if (amneziaWg) R.string.home_tunnel_protocol_amneziawg else CommonR.string.wireguard

@Composable
private fun HomeDetailsRow(label: Int, value: @Composable RowScope.() -> Unit) {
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
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            value()
        }
    }
}
