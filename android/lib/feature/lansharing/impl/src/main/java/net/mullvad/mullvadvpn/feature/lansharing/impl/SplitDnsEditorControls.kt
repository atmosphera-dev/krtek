package net.mullvad.mullvadvpn.feature.lansharing.impl

import android.os.Build
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import net.mullvad.mullvadvpn.lib.model.HomeDnsResolver
import net.mullvad.mullvadvpn.lib.model.LocalBypassRule
import net.mullvad.mullvadvpn.lib.model.SplitDnsDomain
import net.mullvad.mullvadvpn.lib.model.SplitDnsPathMode
import net.mullvad.mullvadvpn.lib.model.SplitDnsPolicy
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SwitchListItem
import net.mullvad.mullvadvpn.lib.ui.component.text.ScreenDescription
import net.mullvad.mullvadvpn.lib.ui.designsystem.DropdownOption
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadExposedDropdownMenuBox
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.SectionHeading
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens

@Composable
internal fun SplitDnsSection(
    state: LocalNetworkSharingUiState,
    actions: SplitDnsActions,
    sdkInt: Int,
) {
    val split = state.policy.splitDns
    val mode = split.effectivePathMode()
    val rule = state.policy.rules.find { it.id == split.localRuleId && mode?.usesLocal == true }
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.mediumPadding)) {
        if (state.splitDnsRepairable) {
            Text(
                stringResource(R.string.split_dns_policy_invalid),
                color = MaterialTheme.colorScheme.error,
            )
        }
        ListGroup {
            SwitchListItem(
                title = stringResource(R.string.split_dns_enable),
                position = Position.Middle,
                isToggled = split.enabled,
                isEnabled = state.policyEditable,
                testTag = "split_dns_enabled",
                onCellClicked = actions.onEnabled,
            )
        }
        SplitDnsSummary(split, mode, rule)
        if (rule != null && split.enabled) SplitDnsHint(rule.usedOn())
        if (sdkInt == Build.VERSION_CODES.P)
            SplitDnsHint(stringResource(R.string.split_dns_android_9_pause))
        PrimaryButton(
            modifier = Modifier.testTag("split_dns_edit"),
            text = stringResource(R.string.split_dns_edit),
            colors = policyButtonColors(),
            onClick = actions.onEdit,
        )
        SplitDnsHint(stringResource(R.string.split_dns_no_fallback))
        SplitDnsHint(stringResource(R.string.split_dns_route_help))
        SplitDnsHint(stringResource(R.string.split_dns_private_dns))
        PrimaryTextButton(
            modifier = Modifier.testTag("split_dns_private_dns_settings"),
            text = stringResource(R.string.split_dns_open_private_dns),
            onClick = actions.onPrivateDnsSettings,
        )
    }
}

@Composable
private fun SplitDnsSummary(
    split: SplitDnsPolicy,
    mode: SplitDnsPathMode?,
    rule: LocalBypassRule?,
) {
    if (split.suffixes.isEmpty() && split.homeResolver == null && mode == null && rule == null)
        return
    ListGroup(Modifier.testTag("split_dns_summary")) {
        if (split.suffixes.isNotEmpty()) {
            SplitDnsSummaryValue(
                R.string.split_dns_domains,
                split.suffixes.map(::splitDnsDomainDisplay),
            )
        }
        split.homeResolver?.let {
            SplitDnsSummaryValue(R.string.split_dns_home_ip, listOf(it.numericAddress))
        }
        mode?.let {
            SplitDnsSummaryValue(R.string.split_dns_connection, listOf(stringResource(it.title())))
        }
        rule?.let {
            SplitDnsSummaryValue(R.string.split_dns_home_network, listOf(it.networkLabel()))
        }
    }
}

@Composable
private fun SplitDnsSummaryValue(label: Int, values: List<String>) {
    MullvadListItem(position = Position.Middle) {
        Column(
            Modifier.fillMaxWidth()
                .padding(
                    end = Dimens.mediumPadding,
                    top = Dimens.smallPadding,
                    bottom = Dimens.smallPadding,
                )
        ) {
            Text(
                stringResource(label),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            values.forEach {
                Text(
                    it,
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurface,
                )
            }
        }
    }
}

@Composable
private fun SplitDnsHint(text: String, modifier: Modifier = Modifier) {
    ScreenDescription(text, modifier = modifier, style = MaterialTheme.typography.bodyMedium)
}

/** Shared form body for standalone setup and WireGuard import review. */
@Composable
internal fun SplitDnsEditorControls(
    draft: SplitDnsDraft,
    rules: List<LocalBypassRule>,
    tunnel: SplitDnsTunnel?,
    options: List<SplitDnsPathMode>,
    enabled: Boolean,
    onUpdate: ((SplitDnsDraft) -> SplitDnsDraft) -> Unit,
    onEditRules: (() -> Unit)? = null,
    explicitPathMode: Boolean = true,
    turnsOn: Boolean = false,
) {
    val resolver = HomeDnsResolver.parse(draft.homeResolver)
    val selectedLocal = draft.selectedLocalRuleId(rules)
    val rule = rules.find { it.id.toString() == selectedLocal }
    Column(
        Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(Dimens.mediumPadding),
    ) {
        SplitDnsDomainFields(draft, enabled, onUpdate)
        SplitDnsResolverField(draft, tunnel, resolver, enabled, onUpdate)
        Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
            SectionHeading(stringResource(R.string.split_dns_connection))
            SplitDnsPathPicker(
                draft.path,
                options,
                rule,
                enabled,
                draft.needsPathSelection(tunnel),
            ) { mode ->
                onUpdate { it.selectPath(mode, tunnel?.id, explicitPathMode) }
            }
            if (draft.path.usesTunnel && (tunnel == null || tunnel.id != draft.homeTunnelId)) {
                SplitDnsHint(stringResource(R.string.split_dns_missing_home_tunnel))
            } else if (draft.path.usesTunnel && tunnel?.enabled == false) {
                SplitDnsHint(stringResource(R.string.split_dns_tunnel_off))
            }
            if (draft.path.usesLocal) {
                SplitDnsHomeNetworkPicker(
                    selectedLocal,
                    matchingLocalRulesForResolver(rules, resolver),
                    resolver,
                    enabled,
                    onEditRules,
                ) { id ->
                    onUpdate { it.copy(localRuleId = id, explicitLocalRule = true) }
                }
            }
        }
        SplitDnsHint(stringResource(R.string.split_dns_no_fallback))
        if (turnsOn) {
            SplitDnsHint(
                stringResource(R.string.split_dns_save_turns_on),
                Modifier.padding(bottom = Dimens.mediumPadding),
            )
        }
    }
}

@Composable
private fun SplitDnsDomainFields(
    draft: SplitDnsDraft,
    enabled: Boolean,
    onUpdate: ((SplitDnsDraft) -> SplitDnsDraft) -> Unit,
) {
    val labels =
        RepeatedFieldLabels(
            R.string.split_dns_domain,
            R.string.split_dns_domain_example,
            R.string.split_dns_add_domain,
            R.string.split_dns_remove_domain,
            { "split_dns_domain_$it" },
            "split_dns_add_domain",
            { "split_dns_remove_$it" },
        )
    val duplicates = draft.domains.mapNotNull { it.canonical() }.groupingBy { it }.eachCount()
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        SectionHeading(stringResource(R.string.split_dns_domains))
        RepeatedFields(
            rows = draft.domains.map { RepeatedFieldRow(it.id, it.text) },
            labels = labels,
            enabled = enabled,
            onUpdate = { rows ->
                onUpdate {
                    it.copy(domains = rows.map { row -> SplitDnsDomainDraft(row.id, row.text) })
                }
            },
            rowError = { row ->
                val domain = SplitDnsDomain.normalize(row.text)
                when {
                    row.text.isEmpty() -> null
                    domain == null -> R.string.split_dns_invalid_domain
                    (duplicates[domain] ?: 0) > 1 -> R.string.split_dns_duplicate_domain
                    else -> null
                }
            },
            rowSupportingText = { row ->
                val name = SplitDnsDomain.normalize(row.text)?.removeSuffix(".")
                if (row.text.isEmpty() || name != null) {
                    SplitDnsHint(
                        stringResource(R.string.split_dns_domain_preview, name ?: "home.arpa")
                    )
                }
            },
        )
    }
}

@Composable
private fun SplitDnsResolverField(
    draft: SplitDnsDraft,
    tunnel: SplitDnsTunnel?,
    resolver: HomeDnsResolver?,
    enabled: Boolean,
    onUpdate: ((SplitDnsDraft) -> SplitDnsDraft) -> Unit,
) {
    val error =
        when {
            draft.homeResolver.isNotEmpty() && resolver == null ->
                R.string.split_dns_invalid_home_ip
            resolver != null && draft.path.usesTunnel && tunnel?.canReach(resolver) == false ->
                R.string.split_dns_tunnel_ip_not_covered
            else -> null
        }
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        SectionHeading(stringResource(R.string.split_dns_server))
        PolicyTextField(
            text = draft.homeResolver,
            label = R.string.split_dns_home_ip,
            placeholder = R.string.split_dns_resolver_example,
            modifier = Modifier.testTag("split_dns_home_ip"),
            enabled = enabled,
            error = error,
            onChange = { value ->
                onUpdate { it.copy(homeResolver = value, importedResolver = false) }
            },
        )
        SplitDnsHint(
            stringResource(
                if (draft.importedResolver) R.string.split_dns_imported_resolver
                else R.string.split_dns_home_ip_help
            )
        )
    }
}

@Composable
private fun SplitDnsPathPicker(
    path: SplitDnsPathMode,
    options: List<SplitDnsPathMode>,
    rule: LocalBypassRule?,
    enabled: Boolean,
    needsSelection: Boolean,
    onSelect: (SplitDnsPathMode) -> Unit,
) {
    val unrestricted = rule?.ssidIds?.isEmpty() == true
    MullvadExposedDropdownMenuBox(
        modifier = Modifier.testTag("home_dns_path"),
        options =
            options.map { mode ->
                DropdownOption(
                    mode.name,
                    stringResource(mode.title()),
                    subtitle = stringResource(mode.subtitle(unrestricted)),
                    testTag =
                        when (mode) {
                            SplitDnsPathMode.Automatic -> "home_dns_path_automatic"
                            SplitDnsPathMode.Tunnel -> "home_dns_path_tunnel"
                            SplitDnsPathMode.Local -> "home_dns_path_direct"
                        },
                )
            },
        selectedId = path.name.takeUnless { needsSelection },
        placeholder = stringResource(path.title()),
        enabled = enabled,
        onSelect = { onSelect(SplitDnsPathMode.valueOf(it)) },
    )
    SplitDnsHint(stringResource(path.subtitle(unrestricted)))
}

@Composable
private fun SplitDnsHomeNetworkPicker(
    selectedId: String?,
    matches: List<LocalBypassRule>,
    resolver: HomeDnsResolver?,
    enabled: Boolean,
    onEditRules: (() -> Unit)?,
    onSelect: (String) -> Unit,
) {
    SectionHeading(stringResource(R.string.split_dns_home_network))
    val selected = matches.find { it.id.toString() == selectedId }
    if (matches.isNotEmpty()) {
        MullvadExposedDropdownMenuBox(
            modifier = Modifier.testTag("split_dns_home_network"),
            label = stringResource(R.string.split_dns_home_network),
            options =
                matches.map {
                    DropdownOption(
                        it.id.toString(),
                        it.networkLabel(),
                        testTag = "split_dns_home_network_${it.id}",
                    )
                },
            selectedId = selectedId,
            enabled = enabled && resolver != null,
            placeholder = stringResource(R.string.split_dns_choose_home_network),
            onSelect = onSelect,
        )
        if (selected?.enabled == false) SplitDnsHint(stringResource(R.string.split_dns_local_off))
    }
    when {
        resolver == null && matches.isEmpty() ->
            SplitDnsHint(stringResource(R.string.split_dns_enter_ip_for_rule))
        resolver != null && (matches.isEmpty() || selectedId != null && selected == null) -> {
            SplitDnsHint(
                stringResource(
                    if (matches.isEmpty()) R.string.split_dns_home_ip_not_covered
                    else R.string.split_dns_selected_rule_not_covered
                )
            )
            if (onEditRules != null) {
                PrimaryTextButton(
                    text = stringResource(R.string.split_dns_edit_local_rules),
                    onClick = onEditRules,
                    isEnabled = enabled,
                )
            }
        }
    }
}

internal fun SplitDnsPathMode.title(): Int =
    when (this) {
        SplitDnsPathMode.Automatic -> R.string.split_dns_path_automatic
        SplitDnsPathMode.Tunnel -> R.string.home_dns_path_tunnel
        SplitDnsPathMode.Local -> R.string.home_dns_path_direct
    }

internal fun SplitDnsPathMode.subtitle(unrestricted: Boolean): Int =
    when (this) {
        SplitDnsPathMode.Automatic ->
            if (unrestricted) R.string.split_dns_path_automatic_any
            else R.string.split_dns_path_automatic_help
        SplitDnsPathMode.Tunnel -> R.string.home_dns_path_tunnel_help
        SplitDnsPathMode.Local -> R.string.split_dns_path_direct_help
    }

@Composable
private fun LocalBypassRule.networkText(): String? =
    ssidIds
        .takeIf { it.isNotEmpty() }
        ?.let { ids ->
            stringResource(R.string.local_access_wifi, ids.joinToString(", ") { it.displayText() })
        }

@Composable
internal fun LocalBypassRule.networkLabel(): String =
    stringResource(
        R.string.split_dns_rule_network,
        name.ifEmpty { stringResource(R.string.local_access_unnamed) },
        networkText() ?: stringResource(R.string.local_access_any_network),
    )

@Composable
private fun LocalBypassRule.usedOn(): String =
    networkText()?.let { stringResource(R.string.split_dns_used_on, it) }
        ?: stringResource(R.string.split_dns_used_on_any_network)
