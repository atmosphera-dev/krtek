package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import net.mullvad.mullvadvpn.lib.ui.resource.R
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class DecoyEntryTest {
    @Test
    fun `strongest disguises should start at the decoy and others should use normal navigation`() {
        assertEquals(DecoyMode.Weather, activeDecoyMode(AppObfuscation.WEATHER))
        assertEquals(DecoyMode.Notes, activeDecoyMode(AppObfuscation.NOTES))
        assertEquals(DecoyMode.Quote, activeDecoyMode(AppObfuscation.BROWSER))
        assertTrue(isDecoyDestination(decoyLaunchKey(AppObfuscation.WEATHER)))
        assertTrue(isDecoyDestination(DecoySettingsNavKey(DecoyMode.Weather)))
        listOf(AppObfuscation.DEFAULT, AppObfuscation.HELMET_SKY_BLUE, AppObfuscation.GAME)
            .forEach {
                assertNull(activeDecoyMode(it))
                assertFalse(isDecoyDestination(decoyLaunchKey(it)))
            }
    }

    @Test
    fun `wmo codes should have distinct family labels and an unknown state`() {
        assertEquals(R.string.decoy_clear_sky, wmoConditionRes(0))
        assertEquals(R.string.decoy_rime_fog, wmoConditionRes(48))
        assertEquals(R.string.decoy_freezing_rain, wmoConditionRes(67))
        assertEquals(R.string.decoy_snow_grains, wmoConditionRes(77))
        assertEquals(R.string.decoy_snow_showers, wmoConditionRes(86))
        assertEquals(R.string.decoy_thunderstorm_hail, wmoConditionRes(99))
        assertEquals(R.string.decoy_unknown_conditions, wmoConditionRes(255))
    }
}
