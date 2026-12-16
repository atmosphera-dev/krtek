package net.mullvad.mullvadvpn.feature.appicon.impl

import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class AppIconSelectionTest {
    @Test
    fun `only a different available icon should be selectable while idle`() {
        val state =
            AppIconUiState(
                availableObfuscations = listOf(AppObfuscation.DEFAULT, AppObfuscation.WEATHER),
                currentAppObfuscation = AppObfuscation.DEFAULT,
            )
        assertTrue(state.canSelectObfuscation(AppObfuscation.WEATHER))
        assertFalse(state.canSelectObfuscation(AppObfuscation.DEFAULT))
        assertFalse(state.canSelectObfuscation(AppObfuscation.NOTES))
        assertFalse(state.copy(applyingChange = true).canSelectObfuscation(AppObfuscation.WEATHER))
    }
}
