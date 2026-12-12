package net.mullvad.mullvadvpn.feature.location.impl

import kotlin.test.assertEquals
import kotlin.test.assertNotEquals
import net.mullvad.mullvadvpn.feature.location.impl.search.expandKey
import net.mullvad.mullvadvpn.feature.location.impl.search.relayListItems
import net.mullvad.mullvadvpn.feature.location.impl.search.relayListItemsSearching
import net.mullvad.mullvadvpn.lib.model.Constraint
import net.mullvad.mullvadvpn.lib.model.GeoLocationId
import net.mullvad.mullvadvpn.lib.model.LatLong
import net.mullvad.mullvadvpn.lib.model.Ownership
import net.mullvad.mullvadvpn.lib.model.ProviderId
import net.mullvad.mullvadvpn.lib.model.RelayItem
import net.mullvad.mullvadvpn.lib.model.RelayItemSelection
import net.mullvad.mullvadvpn.lib.model.RelayListType
import net.mullvad.mullvadvpn.lib.ui.component.relaylist.LocationTreeRow
import net.mullvad.mullvadvpn.lib.ui.component.relaylist.RelayListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import org.junit.jupiter.api.Test

class LocationTreeTest {
    private val countryId = GeoLocationId.Country("us")
    private val cityId = GeoLocationId.City(countryId, "den")
    private val coordinates = LatLong(0f, 0f)
    private val server =
        RelayItem.Location.Relay(
            GeoLocationId.Hostname(cityId, "us-den-wg-001"),
            true,
            coordinates,
            ProviderId("test"),
            Ownership.MullvadOwned,
            false,
            null,
            false,
            "Denver, CO",
            "USA",
        )
    private val city =
        RelayItem.Location.City(cityId, "Denver, CO", coordinates, listOf(server), "USA")
    private val country = RelayItem.Location.Country(countryId, "USA", listOf(city))

    private fun rows(vararg expanded: GeoLocationId): List<RelayListItem.GeoLocationItem> =
        relayListItems(
                RelayListType.Single,
                emptyMap(),
                listOf(country),
                emptyList(),
                null,
                RelayItemSelection.Single(Constraint.Only(countryId)),
                countryId,
                null,
                expanded.map { it.expandKey() }.toSet(),
            )
            .filterIsInstance<RelayListItem.GeoLocationItem>()

    @Test
    fun `should insert Any as the first child and preserve exact selection IDs`() {
        val collapsed = rows().single()
        val opened = rows(countryId, cityId)
        assertEquals(listOf(country, country, city, city, server), opened.map { it.item })
        assertEquals(
            listOf(
                LocationTreeRow.Branch,
                LocationTreeRow.AnyLocation,
                LocationTreeRow.Branch,
                LocationTreeRow.AnyLocation,
                LocationTreeRow.Server,
            ),
            opened.map { it.treeRow },
        )
        assertEquals(collapsed.key, opened.first().key)
        assertNotEquals(opened[0].key, opened[1].key)
        assertEquals(
            listOf(
                Position.Top,
                Position.Middle,
                Position.Middle,
                Position.Middle,
                Position.Bottom,
            ),
            opened.map { it.itemPosition },
        )
        assertEquals(listOf(opened[1]), opened.filter { it.isSelected })
    }

    @Test
    fun `should toggle only branches and select only leaves`() {
        val toggles = mutableListOf<Boolean>()
        val selections = mutableListOf<RelayItem>()
        (rows() + rows(countryId, cityId)).forEach {
            it.onPrimaryAction({ toggles.add(it) }, { selections.add(it) })
        }
        assertEquals(listOf(true, false, false), toggles)
        assertEquals(listOf<RelayItem>(country, city, server), selections)
    }

    @Test
    fun `should keep search results selectable without Any rows`() {
        val matches =
            relayListItemsSearching(
                    "USA",
                    RelayListType.Single,
                    emptyMap(),
                    listOf(country),
                    emptyList(),
                    null,
                    null,
                    setOf(countryId.expandKey()),
                )
                .filterIsInstance<RelayListItem.GeoLocationItem>()
        assertEquals(listOf(country, city), matches.map { it.item })
        var selected: RelayItem? = null
        matches.first().onPrimaryAction({ error("search result expanded") }, { selected = it })
        assertEquals(country, selected)
    }

    @Test
    fun `should prefix whole country and city recent labels only`() {
        val any = { name: String -> "Any, $name" }
        assertEquals("Any, USA", country.recentLocationLabel(any))
        assertEquals("Any, Denver, CO", city.recentLocationLabel(any))
        assertEquals(server.name, server.recentLocationLabel(any))
    }
}
