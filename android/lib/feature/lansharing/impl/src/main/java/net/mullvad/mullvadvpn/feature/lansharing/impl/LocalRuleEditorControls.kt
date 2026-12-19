package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import net.mullvad.mullvadvpn.lib.model.LocalCidr
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SwitchListItem
import net.mullvad.mullvadvpn.lib.ui.component.textfield.CustomTextField
import net.mullvad.mullvadvpn.lib.ui.designsystem.ActionFooter
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.resource.R as CommonR

@Composable
internal fun LocalRuleEditorControls(
    state: LocalNetworkSharingUiState,
    actions: LocalPolicyActions,
) {
    val draft = state.editor.draft ?: return
    val enabled = !state.saving
    Text(
        stringResource(
            if (state.policy.rules.any { it.id.toString() == draft.id })
                R.string.local_access_edit_rule
            else R.string.local_access_add_rule
        ),
        style = MaterialTheme.typography.titleMedium,
    )
    LocalDraftField(draft.name, R.string.local_access_name, "local_access_name", enabled) { value ->
        actions.onUpdate { it.copy(name = value) }
    }
    key(draft.id) {
        RepeatedTextFields(
            values = draft.addresses.split(',').map(String::trim).filter(String::isNotEmpty),
            labels =
                RepeatedFieldLabels(
                    R.string.home_tunnel_local_range_input,
                    R.string.home_tunnel_range_example,
                    R.string.home_tunnel_range_add,
                    R.string.home_tunnel_range_remove,
                    { if (it == 0) "local_access_addresses" else "local_access_addresses_$it" },
                    "local_access_add_range",
                    { "local_access_remove_range_$it" },
                ),
            enabled = enabled,
            onUpdate = { ranges ->
                actions.onUpdate { it.copy(addresses = ranges.joinToString(", ")) }
            },
            rowError = { row ->
                R.string.home_tunnel_range_invalid.takeIf {
                    row.text.isNotEmpty() && LocalCidr.parse(row.text.trim()).isLeft()
                }
            },
            splitInput = ::splitLocalRanges,
        )
    }
    Text(
        stringResource(R.string.local_access_addresses_help),
        style = MaterialTheme.typography.bodyMedium,
    )
    if (state.error == R.string.local_access_invalid_rule) {
        draft.canonicalSuggestion()?.let {
            Text(
                stringResource(R.string.local_access_canonical_suggestion, it),
                color = MaterialTheme.colorScheme.error,
            )
        }
    }
    LocalWifiFields(draft, enabled, actions.onUpdate)
    PrimaryTextButton(
        modifier = Modifier.testTag("local_access_connected_wifi"),
        onClick = actions.onConnectedWifi,
        isEnabled = enabled,
        text = stringResource(R.string.local_access_connected_wifi),
    )
    state.editor.wifiMessage?.let {
        Text(stringResource(it), style = MaterialTheme.typography.bodyMedium)
    }
    SwitchListItem(
        title = stringResource(R.string.local_access_rule_enabled),
        isToggled = draft.enabled,
        isEnabled = enabled,
        onCellClicked = { value -> actions.onUpdate { it.copy(enabled = value) } },
    )
}

internal fun splitLocalRanges(input: String): List<String> =
    if (',' in input || '\n' in input) input.split(',', '\n').map(String::trim) else listOf(input)

/** Save and Cancel for whichever editor is open: a Local rule or the split DNS settings. */
@Composable
internal fun LocalRuleEditorActions(
    state: LocalNetworkSharingUiState,
    actions: LocalPolicyActions,
) {
    val editor = state.splitDnsEditor
    val draft = editor.draft?.takeIf { state.editor.draft == null }
    val candidate = editor.policyWithStagedRule(state.policy)
    val dns = draft != null
    ActionFooter(
        confirmText =
            stringResource(
                when {
                    dns -> R.string.split_dns_save
                    state.editor.repairingSplitDns -> CommonR.string.next
                    else -> R.string.local_access_save
                }
            ),
        cancelText = stringResource(android.R.string.cancel),
        canConfirm =
            if (draft != null) {
                editor.dirty &&
                    candidate != null &&
                    draft.copy(enabled = true).problem(candidate) == null &&
                    draft.replacement(candidate) != null
            } else state.policyEditable || (state.editor.repairingSplitDns && state.policyReadable),
        busy = state.saving,
        onConfirm = if (dns) actions.splitDns.onSave else actions.onSave,
        onCancel = if (dns) actions.splitDns.onClose else actions.onClose,
        error = state.error?.let { stringResource(it) },
        confirmModifier = Modifier.testTag(if (dns) "split_dns_save" else "local_access_save"),
        cancelModifier =
            Modifier.testTag(if (dns) "split_dns_editor_cancel" else "local_access_editor_cancel"),
    )
}

@Composable
private fun LocalWifiFields(
    draft: LocalRuleDraft,
    enabled: Boolean,
    onUpdate: ((LocalRuleDraft) -> LocalRuleDraft) -> Unit,
) {
    Text(
        stringResource(R.string.local_access_wifi_names),
        style = MaterialTheme.typography.titleMedium,
    )
    draft.wifiNames.forEachIndexed { index, wifi ->
        LocalDraftField(
            wifi.text,
            R.string.local_access_wifi_name,
            "local_access_wifi_$index",
            enabled,
        ) { value ->
            onUpdate {
                it.copy(
                    wifiNames =
                        it.wifiNames.mapIndexed { i, field ->
                            if (i == index) LocalWifiDraft(value) else field
                        }
                )
            }
        }
        PrimaryTextButton(
            onClick = {
                onUpdate {
                    it.copy(wifiNames = it.wifiNames.filterIndexed { i, _ -> i != index })
                }
            },
            isEnabled = enabled,
            text = stringResource(R.string.local_access_remove_wifi),
        )
    }
    if (draft.wifiNames.size < LocalNetworkAccess.MAX_SSIDS_PER_RULE)
        PrimaryTextButton(
            modifier = Modifier.testTag("local_access_add_wifi"),
            onClick = { onUpdate { it.copy(wifiNames = it.wifiNames + LocalWifiDraft("")) } },
            isEnabled = enabled,
            text = stringResource(R.string.local_access_add_wifi),
        )
    Text(
        stringResource(R.string.local_access_wifi_help),
        style = MaterialTheme.typography.bodyMedium,
    )
}

@Composable
private fun LocalDraftField(
    value: String,
    label: Int,
    tag: String,
    enabled: Boolean,
    onValue: (String) -> Unit,
) {
    CustomTextField(
        value = value,
        labelText = stringResource(label),
        modifier = Modifier.testTag(tag),
        keyboardType = KeyboardType.Text,
        isEnabled = enabled,
        isValidValue = true,
        isDigitsOnlyAllowed = false,
        onValueChanged = onValue,
        onSubmit = {},
    )
}
