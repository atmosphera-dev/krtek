package net.mullvad.mullvadvpn.lib.ui.designsystem

import androidx.compose.ui.input.InputMode
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import org.junit.jupiter.api.Test

class MullvadExposedDropdownMenuBoxTest {
    @Test
    fun `an empty list should not open`() {
        assertFalse(
            canOpenDropdown(
                enabled = true,
                hasEnabledOption = emptyList<DropdownOption>().any { it.enabled },
            )
        )
    }

    @Test
    fun `a list of unavailable options should not open`() {
        val options = listOf(DropdownOption("disabled", "Disabled", enabled = false))
        assertFalse(canOpenDropdown(enabled = true, hasEnabledOption = options.any { it.enabled }))
    }

    @Test
    fun `a disabled anchor should not open even with an available option`() {
        assertFalse(canOpenDropdown(enabled = false, hasEnabledOption = true))
    }

    @Test
    fun `an enabled anchor should show available options`() {
        assertTrue(canOpenDropdown(enabled = true, hasEnabledOption = true))
    }

    @Test
    fun `an anchor should only show its focus while a keyboard is used`() {
        assertTrue(showsDropdownFocus(focused = true, InputMode.Keyboard))
        assertFalse(showsDropdownFocus(focused = true, InputMode.Touch))
        assertFalse(showsDropdownFocus(focused = false, InputMode.Keyboard))
    }

    @Test
    fun `popup should attach below the anchor when it fits`() {
        val anchor = IntRect(left = 16, top = 200, right = 384, bottom = 256)
        assertEquals(
            IntOffset(16, 256),
            dropdownPosition(anchor, IntSize(400, 800), IntSize(368, 180)),
        )
    }

    @Test
    fun `popup should open above an anchor near the bottom of the window`() {
        val anchor = IntRect(left = 16, top = 650, right = 384, bottom = 706)
        assertEquals(
            IntOffset(16, 470),
            dropdownPosition(anchor, IntSize(400, 800), IntSize(368, 180)),
        )
    }
}
