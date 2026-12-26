package net.mullvad.talpid

import kotlin.test.assertFalse
import kotlin.test.assertTrue
import org.junit.jupiter.api.Test

class OtherVpnNetworksTest {
    private var profiles = false
    private val networks = OtherVpnNetworks { profiles }

    private val own = VpnNetwork(1, own = true, appliesToThisApp = true)
    private val covering = VpnNetwork(2, own = false, appliesToThisApp = true)
    private val notCovering = VpnNetwork(3, own = false, appliesToThisApp = false)

    private fun active(vararg present: VpnNetwork) = networks.otherAppActive(present.toList())

    @Test
    fun `should find no other VPN when there is none or only this app's own`() {
        assertFalse(active())
        assertFalse(active(own))
    }

    @Test
    fun `should find another app's VPN whether or not it covers this app`() {
        assertTrue(active(covering))
        assertTrue(active(notCovering))
        assertFalse(active(), "and notice when it is gone")
    }

    @Test
    fun `should ignore a VPN that was there together with this app's own`() {
        assertFalse(active(own, notCovering))
        assertFalse(active(notCovering), "one of another user")
        assertTrue(active(notCovering, covering))
        // Android can reuse the number for a new network.
        assertFalse(active())
        assertTrue(active(notCovering))
    }

    @Test
    fun `should not blame the VPN of a second profile`() {
        profiles = true
        assertFalse(active(notCovering))
        assertTrue(active(covering))
    }
}
