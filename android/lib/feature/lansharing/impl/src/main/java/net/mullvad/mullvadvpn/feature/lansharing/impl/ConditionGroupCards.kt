package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Error
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import net.mullvad.mullvadvpn.lib.model.HomeConditionGroup
import net.mullvad.mullvadvpn.lib.model.HomeConditionNetwork
import net.mullvad.mullvadvpn.lib.ui.designsystem.DropdownOption
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadExposedDropdownMenuBox
import net.mullvad.mullvadvpn.lib.ui.designsystem.OutlinedPanel
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.resource.R as CommonR
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaInvisible
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive

/** Where the focus goes after a group was added or removed. */
internal sealed interface GroupFocus {
    data class Network(val id: String) : GroupFocus

    data class Remove(val id: String) : GroupFocus

    data object AddGroup : GroupFocus

    /** The switch for all conditions. It can be used whenever a group can be removed. */
    data object Enable : GroupFocus
}

/**
 * To the group that takes the place of the removed one, or to the last one. While the conditions
 * are off, most groups and "Add group" can't be used.
 */
internal fun HomeConditionsDraft.focusAfterRemoving(id: String): GroupFocus {
    val left = withoutGroup(id)
    val next = minOf(groups.indexOfFirst { it.id == id }, left.groups.lastIndex)
    return when {
        next >= 0 && left.canRemove(next) -> GroupFocus.Remove(left.groups[next].id)
        enabled -> GroupFocus.AddGroup
        else -> GroupFocus.Enable
    }
}

@Composable
internal fun ConditionGroupCards(
    draft: HomeConditionsDraft,
    network: HomeConditionNetwork?,
    saving: Boolean,
    onFocusEnable: () -> Unit,
    onUpdate: ((HomeConditionsDraft) -> HomeConditionsDraft) -> Unit,
) {
    var focus by remember { mutableStateOf<GroupFocus?>(null) }
    val add: (ConditionGroupDraft) -> Unit = { added ->
        focus = GroupFocus.Network(added.id)
        onUpdate { it.withGroup(added) }
    }
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        draft.groups.forEachIndexed { index, group ->
            key(group.id) {
                if (index > 0) {
                    Text(
                        stringResource(R.string.home_conditions_or),
                        Modifier.fillMaxWidth().alpha(conditionsAlpha(draft.enabled)),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.bodyMedium,
                        textAlign = TextAlign.Center,
                    )
                }
                ConditionGroupCard(
                    index = index,
                    group = group,
                    mark = draft.markOf(index, network),
                    enabled = draft.enabled,
                    removable = draft.canRemove(index),
                    saving = saving,
                    focus = focus,
                    onFocused = { focus = null },
                    onEdit = { edit -> onUpdate { it.edited(group.id, edit) } },
                    onRemove = {
                        val next = draft.focusAfterRemoving(group.id)
                        // It is there already, and the others only after the change.
                        if (next == GroupFocus.Enable) onFocusEnable() else focus = next
                        onUpdate { it.withoutGroup(group.id) }
                    },
                )
            }
        }
        AddGroupButtons(
            draft,
            network,
            enabled = draft.enabled && !saving,
            focused = focus == GroupFocus.AddGroup,
            onFocused = { focus = null },
            onAdd = add,
        )
    }
}

@Composable
private fun AddGroupButtons(
    draft: HomeConditionsDraft,
    network: HomeConditionNetwork?,
    enabled: Boolean,
    focused: Boolean,
    onFocused: () -> Unit,
    onAdd: (ConditionGroupDraft) -> Unit,
) {
    val requester = remember { FocusRequester() }
    LaunchedEffect(focused) {
        if (focused) {
            requester.requestFocus()
            onFocused()
        }
    }
    // The two for the current network are always there, so that nothing moves when it changes.
    val wifi = currentWifiGroup(network)
    val subnet = currentWifiSubnetGroup(network)
    val addCurrent: (HomeConditionGroup?) -> Unit = { group ->
        group?.let { onAdd(ConditionGroupDraft.from(it)) }
    }
    Column {
        PrimaryTextButton(
            modifier = Modifier.focusRequester(requester).testTag("home_conditions_add_group"),
            text = stringResource(R.string.home_conditions_add_group),
            leadingIcon = { Icon(Icons.Rounded.Add, contentDescription = null) },
            isEnabled = enabled && draft.canAddGroup,
            onClick = { onAdd(ConditionGroupDraft()) },
        )
        PrimaryTextButton(
            text =
                network?.ssid?.let {
                    stringResource(R.string.home_conditions_current_wifi, it.displayText())
                } ?: stringResource(R.string.home_conditions_no_current_wifi),
            isEnabled = enabled && draft.canAdd(wifi),
            onClick = { addCurrent(wifi) },
        )
        PrimaryTextButton(
            text =
                subnet?.cidr?.let { stringResource(R.string.home_conditions_current_subnet, it) }
                    ?: stringResource(R.string.home_conditions_no_current_subnet),
            isEnabled = enabled && draft.canAdd(subnet),
            onClick = { addCurrent(subnet) },
        )
    }
}

internal enum class ConditionGroupMark(val text: Int, val isProblem: Boolean) {
    Repeated(R.string.home_conditions_duplicate, true),
    MatchesNow(R.string.home_conditions_matches_now, false),
}

/** What the heading of a group says, also while it is edited. */
internal fun HomeConditionsDraft.markOf(
    index: Int,
    network: HomeConditionNetwork?,
): ConditionGroupMark? {
    val matches =
        groups[index].group?.let { matchGroup(it, network) == HomeDraftMatch.Match } == true
    return when {
        isRepeated(index) -> ConditionGroupMark.Repeated
        enabled && matches -> ConditionGroupMark.MatchesNow
        else -> null
    }
}

@Composable
private fun ConditionGroupCard(
    index: Int,
    group: ConditionGroupDraft,
    mark: ConditionGroupMark?,
    enabled: Boolean,
    removable: Boolean,
    saving: Boolean,
    focus: GroupFocus?,
    onFocused: () -> Unit,
    onEdit: ((ConditionGroupDraft) -> ConditionGroupDraft) -> Unit,
    onRemove: () -> Unit,
) {
    val placement = remember { BringIntoViewRequester() }
    val networkFocus = remember { FocusRequester() }
    val removeFocus = remember { FocusRequester() }
    LaunchedEffect(focus) {
        when (focus) {
            GroupFocus.Remove(group.id) -> {
                removeFocus.requestFocus()
                onFocused()
            }
            GroupFocus.Network(group.id) -> {
                networkFocus.requestFocus()
                placement.bringIntoView()
                onFocused()
            }
            else -> Unit
        }
    }
    OutlinedPanel(
        Modifier.fillMaxWidth()
            .bringIntoViewRequester(placement)
            .testTag("home_conditions_group_$index")
            .semantics { isTraversalGroup = true }
    ) {
        Column(
            Modifier.padding(horizontal = Dimens.mediumPadding)
                .padding(bottom = Dimens.smallPadding)
        ) {
            ConditionGroupHeading(
                index = index,
                name = stringResource(R.string.home_conditions_group, index + 1),
                mark = mark,
                enabled = enabled,
                removable = removable && !saving,
                removeFocus = removeFocus,
                onRemove = onRemove,
            )
            ConditionGroupFields(
                index,
                group,
                enabled && !saving,
                networkFocus,
                onEdit,
            )
        }
    }
}

/**
 * It always has room for a mark, if necessary below the name, so that one comes and goes without
 * moving anything.
 */
@Composable
private fun ConditionGroupHeading(
    index: Int,
    name: String,
    mark: ConditionGroupMark?,
    enabled: Boolean,
    removable: Boolean,
    removeFocus: FocusRequester,
    onRemove: () -> Unit,
) {
    Row(
        horizontalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        FlowRow(
            Modifier.weight(1f),
            horizontalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
            itemVerticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                name,
                Modifier.alpha(conditionsAlpha(enabled)).semantics { heading() },
                color = MaterialTheme.colorScheme.onSurface,
                style = MaterialTheme.typography.titleMedium,
            )
            Box(Modifier.semantics { liveRegion = LiveRegionMode.Polite }) {
                ConditionGroupMark.entries.forEach {
                    ConditionGroupMarkLabel(
                        it,
                        Modifier.alpha(AlphaInvisible).clearAndSetSemantics {},
                    )
                }
                mark?.let { ConditionGroupMarkLabel(it) }
            }
        }
        IconButton(
            onClick = onRemove,
            modifier =
                Modifier.focusRequester(removeFocus).testTag("home_conditions_remove_$index"),
            enabled = removable,
        ) {
            Icon(Icons.Rounded.Close, stringResource(R.string.home_conditions_remove, name))
        }
    }
}

@Composable
private fun ConditionGroupMarkLabel(mark: ConditionGroupMark, modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    val color = if (mark.isProblem) colors.error else colors.positive
    Row(
        modifier,
        horizontalArrangement = Arrangement.spacedBy(Dimens.tinyPadding),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            if (mark.isProblem) Icons.Rounded.Error else Icons.Rounded.Check,
            contentDescription = null,
            Modifier.size(Dimens.smallIconSize),
            tint = color,
        )
        Text(stringResource(mark.text), color = color, style = MaterialTheme.typography.bodyMedium)
    }
}

@Composable
private fun ConditionGroupFields(
    index: Int,
    group: ConditionGroupDraft,
    enabled: Boolean,
    networkFocus: FocusRequester,
    onEdit: ((ConditionGroupDraft) -> ConditionGroupDraft) -> Unit,
) {
    // The line for errors below each text field is space enough between them.
    Column {
        MullvadExposedDropdownMenuBox(
            modifier =
                // Unlike a text field, it doesn't look any different while it is disabled.
                Modifier.alpha(conditionsAlpha(enabled))
                    .padding(bottom = Dimens.smallPadding)
                    .focusRequester(networkFocus)
                    .testTag("home_conditions_network_$index"),
            label = stringResource(R.string.home_conditions_network),
            options =
                GroupNetworkChoice.entries.map {
                    DropdownOption(
                        it.name,
                        stringResource(it.title()),
                        testTag = "home_conditions_network_${it.name}",
                    )
                },
            selectedId = group.network.name,
            enabled = enabled,
            onSelect = { id -> onEdit { it.copy(network = GroupNetworkChoice.valueOf(id)) } },
        )
        if (group.network == GroupNetworkChoice.Wifi) {
            PolicyTextField(
                text = group.wifiName.text,
                label = R.string.home_conditions_wifi_name,
                placeholder = null,
                modifier = Modifier.testTag("home_conditions_ssid_$index"),
                enabled = enabled,
                // Of what is still missing, only the line above "Save" speaks.
                error = group.wifiNameProblem.takeIf { group.wifiName.text.isNotEmpty() },
                keyboardType = KeyboardType.Text,
                reservesErrorLine = true,
                onChange = { text -> onEdit { it.withWifiName(text) } },
            )
        }
        PolicyTextField(
            text = group.range,
            label = R.string.home_conditions_range,
            placeholder =
                if (group.network == GroupNetworkChoice.Any) R.string.home_tunnel_range_example
                else CommonR.string.any,
            modifier = Modifier.testTag("home_conditions_cidr_$index"),
            enabled = enabled,
            error = group.rangeProblem.takeIf { group.range.isNotEmpty() },
            reservesErrorLine = true,
            onChange = { text -> onEdit { it.copy(range = text) } },
        )
    }
}

private fun GroupNetworkChoice.title(): Int =
    when (this) {
        GroupNetworkChoice.Any -> R.string.home_conditions_any_network
        GroupNetworkChoice.AnyWifi -> R.string.home_conditions_any_wifi
        GroupNetworkChoice.Wifi -> R.string.home_conditions_wifi_name
        GroupNetworkChoice.Ethernet -> CommonR.string.home_conditions_network_ethernet
    }
