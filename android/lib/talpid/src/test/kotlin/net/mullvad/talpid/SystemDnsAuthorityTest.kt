package net.mullvad.talpid

import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import io.mockk.every
import io.mockk.mockk
import java.net.InetAddress
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNotEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class SystemDnsAuthorityTest {
    private var lockdown = false
    private var protects = 0
    private val authority =
        SystemDnsAuthority(
            { lockdown },
            {
                protects++
                true
            },
            supported = true,
        )
    private val network = mockk<Network> { every { networkHandle } returns 7L }
    private val dns = InetAddress.getByName("10.77.10.54")

    @Test
    fun `should verify both the app default and the exact physical network for local probes`() {
        val physical = mockk<Network>()
        val links = mockk<LinkProperties>(relaxed = true)
        val manager = mockk<ConnectivityManager>()
        every { links.isPrivateDnsActive } returns false
        every { links.privateDnsServerName } returns null
        every { manager.activeNetwork } returns network
        every { manager.getLinkProperties(network) } returns links
        every { manager.getLinkProperties(physical) } returns null
        assertTrue(permitsPlaintextProbe(manager, physical, requirePhysical = false))
        assertFalse(permitsPlaintextProbe(manager, physical, requirePhysical = true))

        every { manager.getLinkProperties(physical) } returns links
        assertTrue(permitsPlaintextProbe(manager, physical, requirePhysical = true))
        every { links.isPrivateDnsActive } returns true
        assertFalse(permitsPlaintextProbe(manager, physical, requirePhysical = true))
    }

    @Test
    fun `should identify observed physical transports`() {
        val caps = mockk<NetworkCapabilities>(relaxed = true)
        assertNull(transportName(null))
        assertNull(transportName(caps))
        every { caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) } returns true
        assertEquals("cellular", transportName(caps))
        every { caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) } returns true
        assertEquals("wifi", transportName(caps))
    }

    @Test
    fun `should allow probe plaintext only when Private DNS is verified off`() {
        val links = mockk<LinkProperties>()
        every { links.isPrivateDnsActive } returns false
        every { links.privateDnsServerName } returns null

        assertTrue(permitsPlaintextProbe(links))
        assertFalse(permitsPlaintextProbe(null))

        every { links.privateDnsServerName } returns "private.example"
        assertFalse(permitsPlaintextProbe(links))

        every { links.isPrivateDnsActive } returns true
        assertFalse(permitsPlaintextProbe(links))

        every { links.privateDnsServerName } returns null
        assertFalse(permitsPlaintextProbe(links))
    }

    private fun ready(physical: Boolean = true, authority: SystemDnsAuthority = this.authority) {
        val capabilities = mockk<NetworkCapabilities>(relaxed = true)
        every { capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN) } returns
            physical
        every { capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) } returns
            true
        every { capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_TRUSTED) } returns
            true
        every { capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_FOREGROUND) } returns
            true
        every {
            capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_RESTRICTED)
        } returns true
        authority.onAvailable(network)
        authority.onCapabilitiesChanged(network, capabilities)
        val links = mockk<LinkProperties>(relaxed = true)
        every { links.dnsServers } returns listOf(dns)
        authority.onLinkPropertiesChanged(network, links)
    }

    @Test
    fun `should read lockdown every time and never protect denied queries`() {
        ready()
        val snapshot = checkNotNull(authority.snapshot())
        assertEquals(listOf(dns), snapshot.dnsServers)
        assertTrue(authority.current(snapshot.token))
        lockdown = true
        assertFalse(authority.current(snapshot.token))
        assertEquals(LocalSocketPreparation.STALE, authority.prepare(7, snapshot.token))
        assertEquals(0, protects)
        lockdown = false
        assertTrue(authority.current(snapshot.token))
    }

    @Test
    fun `should retire old tokens across loss and identical return`() {
        ready()
        val old = checkNotNull(authority.snapshot()).token
        authority.onLost(network)
        assertNull(authority.snapshot())
        ready()
        assertNotEquals(old, checkNotNull(authority.snapshot()).token)
        assertFalse(authority.current(old))
    }

    @Test
    fun `should exclude VPN resolvers from system snapshots`() {
        ready(physical = false)
        assertNull(authority.snapshot())
    }

    @Test
    fun `should pause Android nine system DNS without querying lockdown`() {
        val unsupported =
            SystemDnsAuthority(
                { error("no API on Android nine") },
                {
                    protects++
                    true
                },
                supported = false,
                observeForDaemon = true,
            )
        ready(authority = unsupported)
        val physical = checkNotNull(unsupported.ownSnapshot())
        assertEquals(listOf(dns), physical.dnsServers)
        assertNull(unsupported.snapshot())
        assertFalse(unsupported.current(physical.token))
        assertEquals(0, protects)
    }
}
