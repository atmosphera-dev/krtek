package net.mullvad.mullvadvpn.lib.ui.component

import kotlin.test.assertEquals
import org.junit.jupiter.api.Test

class VisibilityToggleIconButtonTest {
    @Test
    fun `description should announce the action for the caller's field`() {
        assertEquals(
            "Show password",
            visibilityToggleDescription(false, "Show password", "Hide password"),
        )
        assertEquals(
            "Hide account number",
            visibilityToggleDescription(true, "Show account number", "Hide account number"),
        )
    }
}
