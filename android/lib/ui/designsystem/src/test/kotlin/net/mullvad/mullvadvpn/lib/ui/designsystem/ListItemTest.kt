package net.mullvad.mullvadvpn.lib.ui.designsystem

import androidx.compose.ui.unit.dp
import kotlin.test.assertEquals
import org.junit.jupiter.api.Test

class ListItemTest {
    @Test
    fun `hierarchy indentation should apply once per depth`() {
        assertEquals(
            listOf(0.dp, 24.dp, 48.dp, 72.dp),
            Hierarchy.entries.map { it.paddingStart(24.dp) },
        )
        assertEquals(listOf(0.dp, 16.dp, 32.dp, 48.dp), Hierarchy.entries.map { it.paddingStart })
    }
}
