package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AccountTree
import androidx.compose.material.icons.rounded.Storage
import androidx.compose.material.icons.rounded.VpnKey
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import net.mullvad.mullvadvpn.lib.model.SplitDnsPolicy
import net.mullvad.mullvadvpn.lib.ui.component.listitem.NavigationListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadCircularProgressIndicatorLarge
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive

@Composable
internal fun SplitDnsScreenContent(
    state: LocalNetworkSharingUiState,
    actions: LocalPolicyActions,
    sdkInt: Int,
) {
    val editor = state.splitDnsEditor
    val draft = editor.draft
    val policy = state.policy
    when {
        state.editor.draft != null -> {
            LocalRuleEditorControls(state, actions)
            LocalPolicyEditConfirmations(state, actions)
        }
        draft != null -> {
            val candidate = editor.policyWithStagedRule(policy) ?: policy
            val tunnel = candidate.homeTunnels.singleOrNull()?.let(SplitDnsTunnel::from)
            SplitDnsEditorControls(
                draft = draft,
                rules = candidate.rules,
                tunnel = tunnel,
                options = splitDnsPaths(tunnel != null, candidate.rules.isNotEmpty()),
                enabled = !state.saving,
                onUpdate = actions.splitDns.onUpdate,
                onEditRules =
                    if (editor.stagedLocalRule == null) actions.onEditLocalRules
                    else ({ actions.onEdit(null) }),
                explicitPathMode = policy.supportsSplitDnsPathModes,
                turnsOn = state.splitDnsEditor.fresh,
            )
            if (editor.stagedLocalRule != null) {
                Text(
                    stringResource(R.string.split_dns_repair_saves_rule),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        !state.policyEditable && !state.splitDnsRepairable -> PolicyStatusMessage(state)
        policy.splitDns == SplitDnsPolicy() -> MullvadCircularProgressIndicatorLarge()
        else -> SplitDnsSection(state, actions.splitDns, sdkInt)
    }
}

@Composable
internal fun SplitDnsEmptyState(state: LocalNetworkSharingUiState, actions: LocalPolicyActions) {
    Column(
        modifier =
            Modifier.fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 32.dp, vertical = Dimens.mediumPadding),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Icon(
            Icons.Rounded.Storage,
            contentDescription = null,
            modifier = Modifier.size(48.dp),
            tint = MaterialTheme.colorScheme.positive,
        )
        Text(
            stringResource(R.string.split_dns_set_up_connection),
            modifier = Modifier.padding(top = 16.dp).testTag("split_dns_setup"),
            style = MaterialTheme.typography.titleLarge,
            textAlign = TextAlign.Center,
        )
        Text(
            stringResource(
                if (state.policy.splitDns == SplitDnsPolicy()) R.string.split_dns_needs_connection
                else R.string.split_dns_repair_needs_connection
            ),
            modifier = Modifier.padding(top = 8.dp, bottom = 24.dp),
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        HomeImportPicker(onSelect = { actions.home(HomeTunnelAction.BeginImport(it)) }) { open ->
            ListGroup {
                NavigationListItem(
                    title = stringResource(R.string.split_dns_import_wireguard),
                    leadingIcon = Icons.Rounded.VpnKey,
                    position = Position.Middle,
                    testTag = "split_dns_import_wireguard",
                    onClick = open,
                )
                NavigationListItem(
                    title = stringResource(R.string.split_dns_add_local_rule),
                    leadingIcon = Icons.Rounded.AccountTree,
                    position = Position.Middle,
                    testTag = "split_dns_add_local_rule",
                    onClick = { actions.onEdit(null) },
                )
            }
        }
    }
}

@Composable
internal fun SplitDnsLoadFailed(busy: Boolean, retry: () -> Unit) {
    Column(
        verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(stringResource(R.string.split_dns_load_failed))
        PrimaryTextButton(
            text = stringResource(R.string.split_dns_retry),
            isEnabled = !busy,
            onClick = retry,
        )
    }
}
