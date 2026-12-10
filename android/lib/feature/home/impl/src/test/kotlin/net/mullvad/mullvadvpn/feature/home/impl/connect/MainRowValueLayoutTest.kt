package net.mullvad.mullvadvpn.feature.home.impl.connect

import kotlin.test.assertFalse
import kotlin.test.assertTrue
import org.junit.jupiter.api.Test

class MainRowValueLayoutTest {
    @Test
    fun `should fit full title and value including their gap or move the value down`() {
        assertTrue(rowValueFitsAlongside(width = 260, title = 112, value = 140, gap = 8))
        assertFalse(rowValueFitsAlongside(width = 259, title = 112, value = 140, gap = 8))
        assertFalse(rowValueFitsAlongside(width = 260, title = 112, value = 300, gap = 8))
    }
}
