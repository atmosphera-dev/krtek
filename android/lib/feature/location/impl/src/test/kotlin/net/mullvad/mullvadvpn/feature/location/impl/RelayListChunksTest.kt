package net.mullvad.mullvadvpn.feature.location.impl

import kotlin.test.assertEquals
import net.mullvad.mullvadvpn.lib.ui.component.relaylist.RelayListItem
import net.mullvad.mullvadvpn.lib.ui.component.relaylist.RelayListItemPreviewData
import org.junit.jupiter.api.Test

class RelayListChunksTest {
    @Test
    fun `headings and empty rows should stay separate while locations preserve their indices`() {
        val rows = RelayListItemPreviewData.generateRelayListItems(false, false)
        val start = rows.indexOf(RelayListItem.LocationHeader) + 1
        val chunks = relayListChunks(rows)

        assertEquals(rows, chunks.flatten())
        assertEquals(rows.take(start).map(::listOf) + listOf(rows.drop(start)), chunks)
        assertEquals(
            listOf(listOf(RelayListItem.LocationHeader), listOf(RelayListItem.EmptyRelayList)),
            relayListChunks(listOf(RelayListItem.LocationHeader, RelayListItem.EmptyRelayList)),
        )
    }
}
