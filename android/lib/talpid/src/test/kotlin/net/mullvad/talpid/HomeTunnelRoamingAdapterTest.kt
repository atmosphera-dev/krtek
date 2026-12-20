package net.mullvad.talpid

import android.net.LinkAddress
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import io.mockk.every
import io.mockk.mockk
import java.net.InetAddress
import net.mullvad.talpid.model.HomeNetworkObservation
import org.junit.jupiter.api.Assertions.assertArrayEquals
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Test

class HomeTunnelRoamingAdapterTest {
    private val wifi = mockk<Network> { every { networkHandle } returns 101L }
    private val mobile = mockk<Network> { every { networkHandle } returns 102L }
    private val protected = mutableListOf<Int>()
    private val authority =
        SystemDnsAuthority(
            { error("Home must not use captured DNS lockdown") },
            { fd ->
                protected.add(fd)
                false
            },
            supported = false,
            observeForDaemon = true,
        )
    private val signals = mutableListOf<Pair<Long, HomeNetworkObservation?>>()
    private val host = "home.example"

    private fun complete(network: Network, onWifi: Boolean, physical: Boolean = true) {
        val capabilities =
            mockk<NetworkCapabilities>(relaxed = true) {
                every { hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN) } returns physical
                every { hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) } returns true
                every { hasCapability(NetworkCapabilities.NET_CAPABILITY_TRUSTED) } returns true
                every { hasCapability(NetworkCapabilities.NET_CAPABILITY_FOREGROUND) } returns true
                every { hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_RESTRICTED) } returns
                    true
                every { hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED) } returns true
                every { hasTransport(NetworkCapabilities.TRANSPORT_WIFI) } returns onWifi
                every { hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) } returns !onWifi
                every { hasTransport(NetworkCapabilities.TRANSPORT_VPN) } returns !physical
            }
        val links =
            mockk<LinkProperties>(relaxed = true) { every { dnsServers } returns emptyList() }
        authority.onAvailable(network)
        authority.onCapabilitiesChanged(network, capabilities)
        authority.onLinkPropertiesChanged(network, links)
    }

    @Test
    fun `should publish exact WiFi to mobile replacement and reject obsolete resolver output`() {
        val endpoint = InetAddress.getByName("192.0.2.22")
        authority.homeSelectionObserver = { token, observed -> signals.add(token to observed) }
        complete(wifi, onWifi = true)
        complete(mobile, onWifi = false)
        val old = signals.last().first
        assertEquals(101L, signals.last().second?.handle)
        assertEquals(HomeNetworkObservation.WIFI, signals.last().second?.transport)
        every { wifi.getAllByName(host) } answers
            {
                // Model a callback on a different thread while Android DNS is blocked.
                val changed = Thread { authority.onLost(wifi) }
                changed.start()
                changed.join(2_000)
                check(!changed.isAlive)
                arrayOf(InetAddress.getByName("192.0.2.11"))
            }
        every { mobile.getAllByName(host) } returns arrayOf(endpoint)
        assertNull(authority.resolveHome(old, host))
        val replacement = signals.last().first
        assertEquals(102L, signals.last().second?.handle)
        assertEquals(HomeNetworkObservation.CELLULAR, signals.last().second?.transport)
        check(replacement > old)
        assertEquals(replacement, authority.ownSnapshot()?.token)
        assertArrayEquals(endpoint.address, authority.resolveHome(replacement, host))
        assertEquals(LocalSocketPreparation.STALE, authority.prepareOwn(41, old))
        assertEquals(LocalSocketPreparation.PROTECT_FAILED, authority.prepareOwn(42, replacement))
        assertEquals(listOf(42), protected)
    }

    @Test
    fun `should publish unavailable for ambiguous selections and never grant a VPN candidate`() {
        authority.homeSelectionObserver = { token, observed -> signals.add(token to observed) }
        complete(wifi, onWifi = false, physical = false)
        assertNull(signals.last().second)
        complete(mobile, onWifi = false)
        val old = signals.last().first
        assertEquals(102L, signals.last().second?.handle)
        val other = mockk<Network> { every { networkHandle } returns 103L }
        complete(other, onWifi = false)
        assertNull(signals.last().second)
        assertNull(authority.resolveHome(old, host))
        assertEquals(LocalSocketPreparation.STALE, authority.prepareOwn(42, old))
        assertEquals(emptyList<Int>(), protected)
        authority.onLost(other)
        assertEquals(102L, signals.last().second?.handle)
        check(signals.last().first > old)
        authority.close()
        assertNull(signals.last().second)
    }

    @Test
    fun `should publish an assigned IPv4 prefix change and ignore link-local IPv4`() {
        authority.homeSelectionObserver = { token, observed -> signals.add(token to observed) }
        complete(wifi, onWifi = true)
        val address = linkAddress("10.4.200.42", 26)
        val linkLocal = linkAddress("169.254.2.3", 16)
        val loopback = linkAddress("127.0.0.1", 8)
        val ipv6 = linkAddress("2001:db8::1", 64)
        val links =
            mockk<LinkProperties>(relaxed = true) {
                every { linkAddresses } returns listOf(address, linkLocal, loopback, ipv6)
            }
        val old = signals.last().first
        authority.onLinkPropertiesChanged(wifi, links)
        val (token, observed) = signals.last()
        check(token > old)
        val assigned = checkNotNull(observed).addresses.single()
        assertEquals("10.4.200.42", assigned.address.hostAddress)
        assertEquals(26.toShort(), assigned.prefixLength)
        authority.onLinkPropertiesChanged(wifi, links)
        assertEquals(token, signals.last().first)
    }

    private fun linkAddress(ip: String, prefix: Int): LinkAddress = mockk {
        every { address } returns InetAddress.getByName(ip)
        every { prefixLength } returns prefix
        every { flags } returns 0
    }
}
