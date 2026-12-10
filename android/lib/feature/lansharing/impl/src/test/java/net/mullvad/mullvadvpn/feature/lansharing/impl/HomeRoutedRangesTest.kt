package net.mullvad.mullvadvpn.feature.lansharing.impl

import kotlin.test.assertEquals
import kotlin.test.assertNull
import net.mullvad.mullvadvpn.lib.model.LocalCidr
import org.junit.jupiter.api.Test

class HomeRoutedRangesTest {
    @Test
    fun `should suggest the subnet of the first IPv4 tunnel address`() {
        assertEquals(
            "10.4.20.0/24",
            suggestedHomeRange(listOf("fd01::3/128", "10.4.20.93/32", "10.8.0.2/32")),
        )
    }

    @Test
    fun `should suggest a 64 bit subnet when the tunnel has only IPv6`() {
        assertEquals(
            "2001:db8:beef:1234::/64",
            suggestedHomeRange(listOf("2001:db8:beef:1234::42/128")),
        )
        assertNull(suggestedHomeRange(emptyList()))
    }

    @Test
    fun `should identify defaults without mistaking other or malformed prefixes for defaults`() {
        assertEquals(
            listOf("0.0.0.0/0", "::/0"),
            homeDefaultRoutes(
                listOf("0.0.0.0/0", "::/0", "0.0.0.0/1", "2001:db8::/32", "invalid/0")
            ),
        )
    }

    @Test
    fun `should validate free entry and mirror equal prefix Local collision checks`() {
        val local = listOf(checkNotNull(LocalCidr.parse("10.0.0.0/16").getOrNull()))
        assertEquals(HomeRangeProblem.Invalid, homeRangeProblem(listOf("10.0.0.1/24"), local))
        assertEquals(HomeRangeProblem.Invalid, homeRangeProblem(listOf(""), local))
        assertEquals(HomeRangeProblem.DefaultRoute, homeRangeProblem(listOf("0.0.0.0/0"), local))
        assertEquals(HomeRangeProblem.DefaultRoute, homeRangeProblem(listOf("::/0"), local))
        assertEquals(
            HomeRangeProblem.LocalCollision,
            homeRangeProblem(listOf("10.0.0.0/16"), local),
        )
        assertEquals(
            HomeRangeProblem.Duplicate,
            homeRangeProblem(listOf("fd00::/64", "FD00:0:0:0::/64"), local),
        )
        assertNull(homeRangeProblem(listOf("10.0.0.0/24", "10.0.0.0/25", "2001:db8::/64"), local))
        assertNull(homeRangeProblem(emptyList(), local))
    }
}
