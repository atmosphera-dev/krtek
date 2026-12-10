package net.mullvad.mullvadvpn.feature.location.impl

import net.mullvad.mullvadvpn.lib.model.RelayItem
import net.mullvad.mullvadvpn.lib.ui.component.relaylist.LocationTreeRow
import net.mullvad.mullvadvpn.lib.ui.component.relaylist.RelayListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.nextDown

internal fun RelayListItem.GeoLocationItem.browseRows(): List<RelayListItem.GeoLocationItem> {
    if (item is RelayItem.Location.Relay) return listOf(copy(treeRow = LocationTreeRow.Server))
    val branch = copy(treeRow = LocationTreeRow.Branch)
    return if (expanded) {
        listOf(
            branch.copy(isSelected = false),
            copy(
                treeRow = LocationTreeRow.AnyLocation,
                expanded = false,
                hierarchy = hierarchy.nextDown(),
            ),
        )
    } else {
        listOf(branch)
    }
}

internal fun RelayListItem.GeoLocationItem.onPrimaryAction(
    onExpand: (Boolean) -> Unit,
    onSelect: (RelayItem) -> Unit,
) {
    if (treeRow == LocationTreeRow.Branch) onExpand(!expanded) else onSelect(item)
}

internal inline fun RelayItem.recentLocationLabel(anyLabel: (String) -> String): String =
    when (this) {
        is RelayItem.Location.Country,
        is RelayItem.Location.City -> anyLabel(name)
        is RelayItem.Location.Relay,
        is RelayItem.CustomList -> name
    }

internal fun groupRowPosition(index: Int, lastIndex: Int): Position =
    when {
        lastIndex == 0 -> Position.Single
        index == 0 -> Position.Top
        index == lastIndex -> Position.Bottom
        else -> Position.Middle
    }
