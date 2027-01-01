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
        val ssid = checkNotNull(SsidIdentity.fromUserText("Home"))
        val range = HomeConditionGroup(GroupNetwork.Any, "10.0.0.0/8")
        val named = HomeConditionGroup(GroupNetwork.Wifi(ssid), "10.0.0.0/8")
        assertTrue(HomeConditions(enabled = true, groups = listOf(range, named)).usesWifiNames)
        assertFalse(HomeConditions(enabled = false, groups = listOf(named)).usesWifiNames)
        val anyWifi = HomeConditionGroup(GroupNetwork.AnyWifi)
        assertFalse(HomeConditions(enabled = true, groups = listOf(range, anyWifi)).usesWifiNames)
    }
}
