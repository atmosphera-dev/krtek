package net.mullvad.mullvadvpn.feature.lansharing.impl

import kotlin.test.assertEquals
import net.mullvad.mullvadvpn.lib.ui.resource.R as CommonR
import org.junit.jupiter.api.Test

class HomeProtocolTest {
    @Test
    fun `ensure each protocol has its own name`() {
        assertEquals(CommonR.string.wireguard, protocolName(amneziaWg = false))
        assertEquals(R.string.home_tunnel_protocol_amneziawg, protocolName(amneziaWg = true))
    }
}
