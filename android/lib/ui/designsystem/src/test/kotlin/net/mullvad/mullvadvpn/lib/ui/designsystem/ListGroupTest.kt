package net.mullvad.mullvadvpn.lib.ui.designsystem

import kotlin.test.assertEquals
import org.junit.jupiter.api.Test

class ListGroupTest {
    @Test
    fun `singleton should own both ends`() {
        assertEquals(Position.Single, listGroupPosition(index = 0, count = 1))
    }

    @Test
    fun `only the first and last rows should own an end`() {
        assertEquals(Position.Top, listGroupPosition(index = 0, count = 4))
        assertEquals(Position.Middle, listGroupPosition(index = 1, count = 4))
        assertEquals(Position.Middle, listGroupPosition(index = 2, count = 4))
        assertEquals(Position.Bottom, listGroupPosition(index = 3, count = 4))
    }
}
