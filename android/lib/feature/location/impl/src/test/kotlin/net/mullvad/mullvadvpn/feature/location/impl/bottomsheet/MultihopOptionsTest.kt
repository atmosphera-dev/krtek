package net.mullvad.mullvadvpn.feature.location.impl.bottomsheet

import kotlin.test.assertFalse
import kotlin.test.assertTrue
import org.junit.jupiter.api.Test

class MultihopOptionsTest {
    @Test
    fun `the action group should appear only when there is a visible action`() {
        assertFalse(hasMultihopOptions(SetAsState.HIDDEN, SetAsState.HIDDEN, false))
        assertTrue(hasMultihopOptions(SetAsState.ENABLED, SetAsState.HIDDEN, false))
        assertTrue(hasMultihopOptions(SetAsState.HIDDEN, SetAsState.ENABLED, false))
        assertTrue(hasMultihopOptions(SetAsState.HIDDEN, SetAsState.HIDDEN, true))
    }
}
