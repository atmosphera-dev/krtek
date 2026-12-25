package net.mullvad.mullvadvpn.feature.appicon.impl

import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import net.mullvad.mullvadvpn.lib.model.LocationAccess
import org.junit.jupiter.api.Assertions.assertEquals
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

    @Test
    fun `only Weather without any location access should ask before switching`() {
        val none = LocationAccess(coarse = false, fine = false, background = false, true)
        assertEquals(
            listOf(AppObfuscation.WEATHER),
            AppObfuscation.entries.filter { needsForecastLocation(it, none) },
        )
        assertFalse(needsForecastLocation(AppObfuscation.WEATHER, none.copy(coarse = true)))
    }
}
