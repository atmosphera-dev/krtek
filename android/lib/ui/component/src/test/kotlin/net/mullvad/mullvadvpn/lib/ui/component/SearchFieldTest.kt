package net.mullvad.mullvadvpn.lib.ui.component

import kotlin.test.assertFalse
import kotlin.test.assertTrue
import org.junit.jupiter.api.Test

class SearchFieldTest {
    @Test
    fun `blank queries should have no clear action`() {
        assertFalse(shouldShowSearchClear("", enabled = true))
        assertFalse(shouldShowSearchClear("  ", enabled = true))
    }

    @Test
    fun `the clear action should follow the editable query state`() {
        assertTrue(shouldShowSearchClear("Berlin", enabled = true))
        assertFalse(shouldShowSearchClear("Berlin", enabled = false))
    }
}
