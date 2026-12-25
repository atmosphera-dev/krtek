package net.mullvad.mullvadvpn.lib.model

import kotlin.test.assertFalse
import kotlin.test.assertTrue
import org.junit.jupiter.api.Test

class LocationAccessTest {
    private val full = LocationAccess(coarse = true, fine = true, background = true, true)

    @Test
    fun `should read wifi names only with precise background access and location on`() {
        assertTrue(full.wifiNames)
        assertFalse(full.copy(coarse = false, fine = false, background = false).wifiNames)
        assertFalse(full.copy(fine = false).wifiNames)
        assertFalse(full.copy(background = false).wifiNames)
        assertFalse(full.copy(switchedOn = false).wifiNames)
    }

    @Test
    fun `should accept approximate or precise foreground access for a forecast`() {
        assertTrue(full.copy(fine = false, background = false).approximate)
        assertTrue(full.copy(coarse = false, background = false).approximate)
        assertFalse(full.copy(coarse = false, fine = false).approximate)
    }

    @Test
    fun `should use wifi names only for enabled conditions that have one`() {
        val wifi = listOf(checkNotNull(SsidIdentity.fromUserText("Home")))
        assertTrue(HomeConditions(enabled = true, ssids = wifi).usesWifiNames)
        assertFalse(HomeConditions(enabled = false, ssids = wifi).usesWifiNames)
        assertFalse(HomeConditions(enabled = true, cidrs = listOf("10.0.0.0/8")).usesWifiNames)
    }
}
