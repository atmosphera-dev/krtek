package net.mullvad.mullvadvpn.feature.location.impl

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.AddBox
import androidx.compose.material.icons.outlined.IndeterminateCheckBox
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import net.mullvad.mullvadvpn.feature.location.api.LocationBottomSheetState
import net.mullvad.mullvadvpn.lib.model.CustomListId
import net.mullvad.mullvadvpn.lib.model.RelayItem
import net.mullvad.mullvadvpn.lib.model.RelayItemId
import net.mullvad.mullvadvpn.lib.model.RelayListType
import net.mullvad.mullvadvpn.lib.ui.component.DividerButton
import net.mullvad.mullvadvpn.lib.ui.component.TopBarIconAction
import net.mullvad.mullvadvpn.lib.ui.component.applyHighlights
import net.mullvad.mullvadvpn.lib.ui.component.listitem.LeadingContentAnimatedVisibility
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SelectableListItem
import net.mullvad.mullvadvpn.lib.ui.component.relaylist.LocationTreeRow
import net.mullvad.mullvadvpn.lib.ui.component.relaylist.RelayListItem
import net.mullvad.mullvadvpn.lib.ui.component.relaylist.SelectableRelayListItem
import net.mullvad.mullvadvpn.lib.ui.component.text.ListItemInfo
import net.mullvad.mullvadvpn.lib.ui.designsystem.Hierarchy
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListHeader
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListItemClickArea
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListItemDefaults
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.SectionHeading
import net.mullvad.mullvadvpn.lib.ui.designsystem.listGroup
import net.mullvad.mullvadvpn.lib.ui.tag.EXPAND_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.LOCATION_CELL_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.RECENT_CELL_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.SELECT_LOCATION_CUSTOM_LIST_HEADER_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.highlight
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive

/** Used by both the select location screen and search select location screen */
@Suppress("LongParameterList")
fun LazyListScope.relayListContent(
    relayListItems: List<RelayListItem>,
    relayListType: RelayListType,
    onSelectRelayItem: (RelayItem) -> Unit,
    onSelectAutomaticEntry: () -> Unit,
    onAutomaticInfoClick: () -> Unit,
    onToggleExpand: (RelayItemId, CustomListId?, Boolean) -> Unit,
    onUpdateBottomSheetState: (LocationBottomSheetState) -> Unit,
    customListHeader: @Composable (RelayListItem.CustomListHeader) -> Unit = {},
    locationHeader: @Composable () -> Unit = { RelayLocationHeader() },
) {
    val rowContent: @Composable (RelayListItem) -> Unit = { listItem ->
        when (listItem) {
            is RelayListItem.CustomListHeader -> customListHeader(listItem)
            is RelayListItem.CustomListItem ->
                CustomListItem(
                    listItem = listItem,
                    relayListType = relayListType,
                    annotatedTitle =
                        listItem.highlights?.applyHighlights(
                            listItem.item.name,
                            highlightColor = MaterialTheme.colorScheme.highlight,
                        ),
                    onSelect = onSelectRelayItem,
                    onToggleExpand = onToggleExpand,
                    onUpdateBottomSheetState = onUpdateBottomSheetState,
                )

            is RelayListItem.CustomListEntryItem ->
                CustomListEntryItem(
                    listItem = listItem,
                    relayListType = relayListType,
                    onSelect = onSelectRelayItem,
                    onToggleExpand = onToggleExpand,
                    onUpdateBottomSheetState = onUpdateBottomSheetState,
                )

            is RelayListItem.CustomListFooter -> CustomListFooter(listItem)
            RelayListItem.LocationHeader -> locationHeader()
            is RelayListItem.AutomaticEntryItem ->
                AutomaticItem(
                    listItem,
                    onSelectAutomaticEntry = onSelectAutomaticEntry,
                    onAutomaticInfoClick = onAutomaticInfoClick,
                )

            is RelayListItem.GeoLocationItem ->
                GeoLocationItem(
                    listItem = listItem,
                    relayListType = relayListType,
                    annotatedTitle =
                        listItem.highlights?.applyHighlights(
                            listItem.item.name,
                            highlightColor = MaterialTheme.colorScheme.highlight,
                        ),
                    onSelect = onSelectRelayItem,
                    onToggleExpand = onToggleExpand,
                    onUpdateBottomSheetState = onUpdateBottomSheetState,
                )

            RelayListItem.RecentsListHeader -> RecentsListHeader()
            is RelayListItem.RecentListItem ->
                RecentListItem(
                    listItem = listItem,
                    relayListType = relayListType,
                    onSelect = onSelectRelayItem,
                    onUpdateBottomSheetState = onUpdateBottomSheetState,
                )

            RelayListItem.RecentsListFooter -> RecentsListFooter()
            is RelayListItem.EmptyRelayList -> EmptyRelayListText()
            is RelayListItem.LocationsEmptyText -> LocationsEmptyText(listItem.searchTerm)
            is RelayListItem.SectionDivider -> SectionDivider()
        }
    }

    relayListRows(relayListItems, rowContent)
}

private fun LazyListScope.relayListRows(
    relayListItems: List<RelayListItem>,
    rowContent: @Composable (RelayListItem) -> Unit,
) {
    relayListChunks(relayListItems).forEach { rows ->
        val first = rows.first()
        val section = first.groupKey()
        if (section == null) {
            item(key = first.key, contentType = first.contentType) {
                Column(modifier = Modifier.animateItem()) { rowContent(first) }
            }
        } else {
            listGroup(
                sectionKey = section,
                rows = rows,
                key = { it.key.toString() },
                contentType = RelayListItem::contentType,
                rowContent = rowContent,
            )
        }
    }
}

private fun RelayListItem.groupKey(): String? =
    when (this) {
        is RelayListItem.CustomListItem,
        is RelayListItem.CustomListEntryItem -> "customLists"
        is RelayListItem.AutomaticEntryItem.RelayList,
        is RelayListItem.GeoLocationItem -> "locations"
        else -> null
    }

/** Keep one lazy item per input row so the list's scroll indices stay valid. */
internal fun relayListChunks(items: List<RelayListItem>): List<List<RelayListItem>> = buildList {
    var start = 0
    while (start < items.size) {
        val section = items[start].groupKey()
        var end = start + 1
        if (section != null) {
            while (end < items.size && items[end].groupKey() == section) end += 1
        }
        add(items.subList(start, end))
        start = end
    }
}

@Composable
private fun LocationsEmptyText(searchTerm: String) {
    Text(
        text = stringResource(R.string.search_no_matches_for_text, searchTerm),
        style = MaterialTheme.typography.bodyMedium,
        textAlign = TextAlign.Center,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier.padding(Dimens.cellVerticalSpacing),
    )
}

@Composable
private fun Modifier.positionalPadding(itemPosition: Position): Modifier =
    when (itemPosition) {
        Position.Top,
        Position.Single -> padding(top = Dimens.miniPadding)

        Position.Middle -> padding(top = Dimens.listItemDivider)
        Position.Bottom -> padding(top = Dimens.listItemDivider, bottom = Dimens.miniPadding)
    }

@Composable
private fun AutomaticItem(
    listItem: RelayListItem.AutomaticEntryItem,
    onSelectAutomaticEntry: () -> Unit,
    onAutomaticInfoClick: () -> Unit,
) {
    val colors = ListItemDefaults.colors()
    val padding =
        if (listItem is RelayListItem.AutomaticEntryItem.Recent) {
            Modifier.positionalPadding(listItem.itemPosition)
        } else Modifier

    MullvadListItem(
        modifier = padding.testTag(LOCATION_CELL_TEST_TAG),
        isSelected = listItem.isSelected,
        isEnabled = true,
        onClick = onSelectAutomaticEntry,
        colors = colors,
        mainClickArea = ListItemClickArea.LeadingAndMain,
        leadingContent = {
            LeadingContentAnimatedVisibility(
                modifier = Modifier.align(Alignment.Center),
                visible = listItem.isSelected,
            ) {
                if (listItem.isSelected) {
                    Icon(
                        modifier = Modifier.padding(end = Dimens.smallPadding),
                        imageVector = Icons.Rounded.Check,
                        contentDescription = null,
                    )
                }
            }
        },
        content = {
            Text(
                text = stringResource(R.string.automatic),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        },
        trailingContent = {
            DividerButton(onClick = onAutomaticInfoClick, icon = Icons.Rounded.Info)
        },
    )
}

@Composable
private fun GeoLocationItem(
    listItem: RelayListItem.GeoLocationItem,
    relayListType: RelayListType,
    annotatedTitle: AnnotatedString?,
    onSelect: (RelayItem) -> Unit,
    onToggleExpand: (RelayItemId, CustomListId?, Boolean) -> Unit,
    onUpdateBottomSheetState: (LocationBottomSheetState) -> Unit,
) {
    val isBranch = listItem.treeRow == LocationTreeRow.Branch
    val isAny = listItem.treeRow == LocationTreeRow.AnyLocation
    val toggle = { expand: Boolean -> onToggleExpand(listItem.item.id, null, expand) }
    val toggleLabel = stringResource(if (listItem.expanded) R.string.collapse else R.string.expand)
    SelectableRelayListItem(
        relayListItem = listItem,
        position = Position.Middle,
        annotatedTitle =
            if (isAny) AnnotatedString(stringResource(R.string.any_location)) else annotatedTitle,
        onClick = { listItem.onPrimaryAction(toggle, onSelect) },
        onLongClick = {
            onUpdateBottomSheetState(
                LocationBottomSheetState.ShowLocationBottomSheet(
                    item = listItem.item,
                    relayListType = relayListType,
                )
            )
        },
        onToggleExpand = toggle,
        modifier =
            Modifier.testTag(LOCATION_CELL_TEST_TAG)
                .then(
                    if (isBranch) Modifier.semantics { stateDescription = toggleLabel }
                    else Modifier
                ),
        showMultihopWhenNeededIcon = listItem.needsOtherEntry,
        branchControl = if (isBranch) ({ LocationExpandIcon(listItem.expanded) }) else null,
        subtitle = listItem.item.name.takeIf { isAny },
    )
}

@Composable
private fun LocationExpandIcon(expanded: Boolean) {
    Icon(
        imageVector = if (expanded) Icons.Outlined.IndeterminateCheckBox else Icons.Outlined.AddBox,
        contentDescription = null,
        modifier = Modifier.padding(end = Dimens.smallPadding).testTag(EXPAND_BUTTON_TEST_TAG),
        tint = MaterialTheme.colorScheme.positive,
    )
}

@Composable
private fun RecentListItem(
    listItem: RelayListItem.RecentListItem,
    relayListType: RelayListType,
    onSelect: (RelayItem) -> Unit,
    onUpdateBottomSheetState: (LocationBottomSheetState) -> Unit,
) {
    val subtitle =
        when (val relayItem = listItem.item) {
            is RelayItem.Location.Relay ->
                stringResource(
                    R.string.country_comma_city,
                    relayItem.countryName,
                    relayItem.cityName,
                )

            is RelayItem.Location.City -> relayItem.countryName
            is RelayItem.Location.Country,
            is RelayItem.CustomList -> null
        }

    SelectableListItem(
        modifier = Modifier.positionalPadding(listItem.itemPosition),
        position = listItem.itemPosition,
        isSelected = listItem.isSelected,
        isEnabled = listItem.item.active,
        testTag = RECENT_CELL_TEST_TAG,
        title =
            listItem.item.recentLocationLabel { stringResource(R.string.any_comma_location, it) },
        subtitle = subtitle,
        onClick = { onSelect(listItem.item) },
        onLongClick = {
            when (val entry = listItem.item) {
                is RelayItem.CustomList ->
                    onUpdateBottomSheetState(
                        LocationBottomSheetState.ShowEditCustomListBottomSheet(
                            item = entry,
                            relayListType = relayListType,
                        )
                    )

                is RelayItem.Location ->
                    onUpdateBottomSheetState(
                        LocationBottomSheetState.ShowLocationBottomSheet(
                            item = entry,
                            relayListType = relayListType,
                        )
                    )
            }
        },
    )
}

@Composable
private fun CustomListItem(
    listItem: RelayListItem.CustomListItem,
    relayListType: RelayListType,
    annotatedTitle: AnnotatedString? = null,
    onSelect: (RelayItem) -> Unit,
    onToggleExpand: (RelayItemId, CustomListId?, Boolean) -> Unit,
    onUpdateBottomSheetState: (LocationBottomSheetState) -> Unit,
) {
    SelectableRelayListItem(
        relayListItem = listItem,
        position = Position.Middle,
        annotatedTitle = annotatedTitle,
        onClick = { onSelect(listItem.item) },
        onLongClick = {
            onUpdateBottomSheetState(
                LocationBottomSheetState.ShowEditCustomListBottomSheet(
                    item = listItem.item,
                    relayListType = relayListType,
                )
            )
        },
        onToggleExpand = { onToggleExpand(listItem.item.id, null, it) },
    )
}

@Composable
private fun CustomListEntryItem(
    listItem: RelayListItem.CustomListEntryItem,
    relayListType: RelayListType,
    onSelect: (RelayItem) -> Unit,
    onToggleExpand: (RelayItemId, CustomListId?, Boolean) -> Unit,
    onUpdateBottomSheetState: (LocationBottomSheetState) -> Unit,
) {
    SelectableRelayListItem(
        relayListItem = listItem,
        position = Position.Middle,
        onClick = { onSelect(listItem.item) },
        // Only direct children can be removed
        onLongClick =
            if (listItem.hierarchy == Hierarchy.Child1) {
                {
                    onUpdateBottomSheetState(
                        LocationBottomSheetState.ShowCustomListsEntryBottomSheet(
                            customListId = listItem.parentId,
                            item = listItem.item,
                            relayListType = relayListType,
                        )
                    )
                }
            } else {
                null
            },
        onToggleExpand = { expand: Boolean ->
            onToggleExpand(listItem.item.id, listItem.parentId, expand)
        },
        showMultihopWhenNeededIcon = listItem.needsOtherEntry,
    )
}

@Composable
fun CustomListHeader(addCustomList: () -> Unit, editCustomLists: (() -> Unit)?) {
    ListHeader(
        { Text(stringResource(R.string.custom_lists), overflow = TextOverflow.Ellipsis) },
        actions = {
            TopBarIconAction(
                icon = Icons.Rounded.Add,
                contentDescription = stringResource(R.string.new_list),
                onClick = addCustomList,
            )
            if (editCustomLists != null) {
                TopBarIconAction(
                    icon = Icons.Rounded.Edit,
                    contentDescription = stringResource(R.string.edit_lists),
                    onClick = editCustomLists,
                )
            }
        },
        modifier = Modifier.testTag(SELECT_LOCATION_CUSTOM_LIST_HEADER_TEST_TAG),
    )
}

@Composable
private fun CustomListFooter(item: RelayListItem.CustomListFooter) {
    ListItemInfo(
        text =
            if (item.hasCustomList) {
                stringResource(R.string.to_add_locations_to_a_list)
            } else {
                stringResource(R.string.to_create_a_custom_list)
            }
    )
}

@Composable
private fun RelayLocationHeader() {
    SectionHeading(
        stringResource(R.string.all_locations),
        Modifier.fillMaxWidth().padding(top = Dimens.mediumPadding),
    )
}

@Composable
private fun RecentsListHeader() {
    SectionHeading(
        stringResource(R.string.recents),
        Modifier.fillMaxWidth().padding(top = Dimens.mediumPadding),
    )
}

@Composable
private fun RecentsListFooter() {
    ListItemInfo(text = stringResource(R.string.no_recent_selection))
}

@Composable
private fun SectionDivider() {
    Spacer(modifier = Modifier.height(Dimens.cellVerticalSpacing))
}
