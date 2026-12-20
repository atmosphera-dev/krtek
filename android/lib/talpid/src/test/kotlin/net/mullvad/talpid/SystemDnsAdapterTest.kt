package net.mullvad.talpid

import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.ParcelFileDescriptor
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkConstructor
import io.mockk.mockkStatic
import io.mockk.unmockkAll
import io.mockk.verify
import io.mockk.verifyOrder
import java.io.FileDescriptor
import java.net.InetAddress
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit.SECONDS
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNotEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.params.ParameterizedTest
import org.junit.jupiter.params.provider.ValueSource

@OptIn(ExperimentalCoroutinesApi::class)
class SystemDnsAdapterTest {
    private val wifi = mockk<Network> { every { networkHandle } returns 120L }
    private val cell = mockk<Network> { every { networkHandle } returns 121L }
    private var lockdown = false
    private var localHandle: Long? = null
    private val protect = mockk<(Int) -> Boolean>()
    private val authority =
        SystemDnsAuthority(
            { lockdown },
            protect,
            supported = true,
            localNetwork = { localHandle },
        )

    @AfterEach fun cleanup() = unmockkAll()

    private fun capabilities(
        validated: Boolean = true,
        local: Boolean = true,
        foreground: Boolean = true,
    ) =
        mockk<NetworkCapabilities>(relaxed = true) {
            every { hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN) } returns true
            every { hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) } returns true
            every { hasCapability(NetworkCapabilities.NET_CAPABILITY_TRUSTED) } returns true
            every { hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_RESTRICTED) } returns true
            every { hasCapability(NetworkCapabilities.NET_CAPABILITY_FOREGROUND) } returns
                foreground
            every { hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED) } returns validated
            every { hasTransport(NetworkCapabilities.TRANSPORT_WIFI) } returns local
            every { hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) } returns !local
        }

    private fun ready(
        network: Network,
        resolver: String,
        validated: Boolean = true,
        local: Boolean = true,
    ) {
        authority.onAvailable(network)
        authority.onCapabilitiesChanged(network, capabilities(validated, local))
        val links = mockk<LinkProperties>(relaxed = true)
        every { links.dnsServers } returns listOf(InetAddress.getByName(resolver))
        authority.onLinkPropertiesChanged(network, links)
    }

    @Suppress("DEPRECATION") // Test the initial-set read used by the passive adapter.
    private fun TestScope.register(
        initial: Array<Network> = emptyArray(),
        initialCapabilities: Map<Network, NetworkCapabilities> = emptyMap(),
    ): ConnectivityManager {
        mockkConstructor(NetworkRequest.Builder::class)
        val builder = mockk<NetworkRequest.Builder>(relaxed = true)
        every { builder.addCapability(any()) } returns builder
        every { builder.build() } returns mockk()
        every { anyConstructed<NetworkRequest.Builder>().addCapability(any()) } returns builder
        val manager = mockk<ConnectivityManager>(relaxed = true)
        every { manager.allNetworks } returns initial
        initial.forEach {
            every { manager.getNetworkCapabilities(it) } returns
                (initialCapabilities[it] ?: capabilities())
        }
        authority.register(manager, backgroundScope)
        verify { builder.addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) }
        verify { builder.addCapability(NetworkCapabilities.NET_CAPABILITY_FOREGROUND) }
        return manager
    }

    @Test
    fun `should register only a passive non VPN Internet feed and unregister exactly it`() =
        runTest {
            val manager = register()
            verify(exactly = 1) {
                manager.registerNetworkCallback(any<NetworkRequest>(), authority)
            }
            verify(exactly = 0) {
                manager.registerDefaultNetworkCallback(any<ConnectivityManager.NetworkCallback>())
            }
            verify(exactly = 0) {
                manager.requestNetwork(
                    any<NetworkRequest>(),
                    any<ConnectivityManager.NetworkCallback>(),
                )
            }
            verify {
                anyConstructed<NetworkRequest.Builder>()
                    .addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
            }
            authority.close()
            verify(exactly = 1) { manager.unregisterNetworkCallback(authority) }
            ready(wifi, "10.77.10.54")
            assertNull(authority.snapshot(), "late callback must not reopen closed ownership")
        }

    @Test
    fun `should await the complete initial set and revoke during ambiguous selection`() = runTest {
        register(arrayOf(wifi, cell))
        ready(wifi, "10.77.10.54")
        assertNull(authority.snapshot())
        ready(cell, "10.77.10.55", local = false)
        val first = checkNotNull(authority.snapshot())
        assertEquals(listOf(InetAddress.getByName("10.77.10.54")), first.dnsServers)
        authority.onCapabilitiesChanged(cell, capabilities())
        assertNull(authority.snapshot())
        assertFalse(authority.current(first.token))
        authority.onLost(cell)
        assertNotEquals(first.token, checkNotNull(authority.snapshot()).token)
    }

    @Test
    fun `should protect then bind the selected network and reread lockdown for every operation`() {
        ready(wifi, "10.77.10.54")
        val snapshot = checkNotNull(authority.snapshot())
        val descriptor = mockk<ParcelFileDescriptor>(relaxed = true)
        val file = FileDescriptor()
        mockkStatic(ParcelFileDescriptor::class)
        every { ParcelFileDescriptor.fromFd(7) } returns descriptor
        every { descriptor.fileDescriptor } returns file
        every { protect(7) } returns true
        every { wifi.bindSocket(file) } returns Unit
        assertEquals(LocalSocketPreparation.READY, authority.prepare(7, snapshot.token))
        verifyOrder {
            protect(7)
            wifi.bindSocket(file)
            descriptor.close()
        }
        lockdown = true
        assertFalse(authority.current(snapshot.token))
        assertEquals(LocalSocketPreparation.STALE, authority.prepare(7, snapshot.token))
        verify(exactly = 1) { protect(7) }
        lockdown = false
        assertTrue(authority.current(snapshot.token))
    }

    @ParameterizedTest
    @ValueSource(booleans = [false, true])
    fun `should retire the prepared DNS socket after loss while bind is parked`(own: Boolean) {
        ready(wifi, "10.77.10.54")
        ready(cell, "10.77.10.55", local = false)
        val original = checkNotNull(authority.snapshot())
        val parked = CountDownLatch(1)
        val release = CountDownLatch(1)
        val descriptor = mockk<ParcelFileDescriptor>(relaxed = true)
        val file = FileDescriptor()
        mockkStatic(ParcelFileDescriptor::class)
        every { ParcelFileDescriptor.fromFd(7) } returns descriptor
        every { descriptor.fileDescriptor } returns file
        every { protect(7) } returns true
        every { wifi.bindSocket(file) } answers
            {
                parked.countDown()
                release.await()
            }

        val workers = Executors.newScheduledThreadPool(2)
        try {
            val completion =
                workers.submit<Int> {
                    if (own) authority.prepareOwn(7, original.token)
                    else authority.prepare(7, original.token)
                }
            assertTrue(parked.await(10, SECONDS), "DNS bind never entered the mock")
            // Rescue the test if a regression holds the monitor. The assertion is about order.
            val watchdog = workers.schedule({ release.countDown() }, 10, SECONDS)
            assertEquals(original.token, authority.snapshot()?.token)
            assertTrue(authority.current(original.token))
            authority.onLost(wifi)
            assertFalse(authority.current(original.token, own))
            val replacement = checkNotNull(authority.snapshot())
            assertNotEquals(original.token, replacement.token)
            assertEquals(listOf(InetAddress.getByName("10.77.10.55")), replacement.dnsServers)
            assertEquals(
                1L,
                release.count,
                "DNS selection and loss must finish before bind release",
            )
            watchdog.cancel(false)
            release.countDown()

            assertEquals(LocalSocketPreparation.STALE, completion.get(10, SECONDS))
            verify(exactly = 1) { wifi.bindSocket(file) }
            verify(exactly = 0) { cell.bindSocket(any<FileDescriptor>()) }
            verify(exactly = 1) { descriptor.close() }
        } finally {
            release.countDown()
            workers.shutdownNow()
            workers.awaitTermination(10, SECONDS)
        }
    }

    @Test
    fun `should reject prepared ordinary DNS when lockdown turns on during bind`() {
        ready(wifi, "10.77.10.54")
        val original = checkNotNull(authority.snapshot())
        val descriptor = mockk<ParcelFileDescriptor>(relaxed = true)
        val file = FileDescriptor()
        mockkStatic(ParcelFileDescriptor::class)
        every { ParcelFileDescriptor.fromFd(7) } returns descriptor
        every { descriptor.fileDescriptor } returns file
        every { protect(7) } returns true
        every { wifi.bindSocket(file) } answers { lockdown = true }

        assertEquals(LocalSocketPreparation.STALE, authority.prepare(7, original.token))
        assertTrue(authority.current(original.token, own = true))
        verify(exactly = 1) { descriptor.close() }
    }

    @Test
    fun `should use only the physical resolver and protect before binding under lockdown for own DNS`() {
        ready(wifi, "10.77.10.54")
        ready(cell, "10.77.10.55")
        val vpn = capabilities()
        every { vpn.hasTransport(NetworkCapabilities.TRANSPORT_VPN) } returns true
        authority.onCapabilitiesChanged(cell, vpn)
        lockdown = true

        val snapshot = checkNotNull(authority.ownSnapshot())
        assertEquals(listOf(InetAddress.getByName("10.77.10.54")), snapshot.dnsServers)
        val descriptor = mockk<ParcelFileDescriptor>(relaxed = true)
        val file = FileDescriptor()
        mockkStatic(ParcelFileDescriptor::class)
        every { ParcelFileDescriptor.fromFd(9) } returns descriptor
        every { descriptor.fileDescriptor } returns file
        every { protect(9) } returns true
        every { wifi.bindSocket(file) } returns Unit
        assertEquals(LocalSocketPreparation.STALE, authority.prepare(9, snapshot.token))
        assertEquals(LocalSocketPreparation.READY, authority.prepareOwn(9, snapshot.token))
        verifyOrder {
            protect(9)
            wifi.bindSocket(file)
            descriptor.close()
        }
        verify(exactly = 0) { cell.bindSocket(any<FileDescriptor>()) }
    }

    @Test
    fun `should refuse absent ambiguous and stale authority and protection denial for own DNS`() {
        assertNull(authority.ownSnapshot())
        ready(wifi, "10.77.10.54")
        val first = checkNotNull(authority.ownSnapshot())
        every { protect(9) } returns false
        assertEquals(LocalSocketPreparation.PROTECT_FAILED, authority.prepareOwn(9, first.token))
        ready(cell, "10.77.10.55")
        assertNull(authority.ownSnapshot())
        assertEquals(LocalSocketPreparation.STALE, authority.prepareOwn(9, first.token))
        authority.onLost(cell)
        assertNotEquals(first.token, checkNotNull(authority.ownSnapshot()).token)
        assertEquals(LocalSocketPreparation.STALE, authority.prepareOwn(9, first.token))
        authority.onLost(wifi)
        assertNull(authority.ownSnapshot())
        verify(exactly = 1) { protect(9) }
        verify(exactly = 0) { wifi.bindSocket(any<FileDescriptor>()) }
    }

    @Test
    fun `should not enable ordinary DNS from daemon observation on Android nine`() {
        val legacy =
            SystemDnsAuthority(
                { error("no lockdown API") },
                protect,
                supported = false,
                observeForDaemon = true,
            )
        legacy.onAvailable(wifi)
        legacy.onCapabilitiesChanged(wifi, capabilities())
        val links = mockk<LinkProperties>(relaxed = true)
        every { links.dnsServers } returns listOf(InetAddress.getByName("10.77.10.54"))
        legacy.onLinkPropertiesChanged(wifi, links)
        val snapshot = checkNotNull(legacy.ownSnapshot())
        assertNull(legacy.snapshot())
        assertEquals(0L, legacy.failureToken())
        assertEquals(LocalSocketPreparation.STALE, legacy.prepare(9, snapshot.token))
    }

    @Test
    fun `should not substitute a different networks resolvers when the selected list is empty`() {
        ready(wifi, "10.77.10.54")
        ready(cell, "10.77.10.55", local = false)
        val links = mockk<LinkProperties>(relaxed = true)
        every { links.dnsServers } returns emptyList()
        authority.onLinkPropertiesChanged(wifi, links)
        assertEquals(emptyList<InetAddress>(), checkNotNull(authority.snapshot()).dnsServers)
    }

    @Test
    fun `should follow the current Local selection and retire its token when it changes`() {
        ready(wifi, "10.77.10.54", validated = false)
        ready(cell, "10.77.10.55", local = false)
        localHandle = 120
        val local = checkNotNull(authority.snapshot())
        assertEquals(listOf(InetAddress.getByName("10.77.10.54")), local.dnsServers)
        localHandle = null
        assertFalse(authority.current(local.token))
        assertEquals(
            listOf(InetAddress.getByName("10.77.10.55")),
            checkNotNull(authority.snapshot()).dnsServers,
        )
    }

    @Test
    fun `should keep Android nine paused without registering a network request`() = runTest {
        val manager = mockk<ConnectivityManager>()
        val unsupported =
            SystemDnsAuthority({ error("no lockdown API") }, protect, supported = false)
        unsupported.register(manager, backgroundScope)
        assertNull(unsupported.snapshot())
        unsupported.close()
        verify(exactly = 0) { manager.registerNetworkCallback(any<NetworkRequest>(), unsupported) }
        verify(exactly = 0) { manager.unregisterNetworkCallback(unsupported) }
    }

    @Test
    fun `should not await initial networks that the passive request cannot observe`() = runTest {
        val untrusted = capabilities()
        every { untrusted.hasCapability(NetworkCapabilities.NET_CAPABILITY_TRUSTED) } returns false
        register(arrayOf(wifi, cell), mapOf(cell to untrusted))
        ready(wifi, "10.77.10.54")
        assertEquals(
            listOf(InetAddress.getByName("10.77.10.54")),
            checkNotNull(authority.snapshot()).dnsServers,
        )
    }

    @Test
    fun `should report Home ready on restart despite a silent background network in allNetworks`() =
        runTest {
            val readiness = mutableListOf<Pair<Long, Boolean>>()
            authority.homeSelectionObserver = { token, observed ->
                readiness += token to (observed != null)
            }
            register(arrayOf(wifi, cell), mapOf(cell to capabilities(foreground = false)))
            ready(wifi, "10.77.10.54")

            assertEquals(listOf(false, true), readiness.map { it.second })
            assertNotEquals(readiness.first().first, readiness.last().first)
        }

    @Test
    @Suppress("DEPRECATION")
    fun `should publish Home readiness when a startup member disappears without callbacks`() =
        runTest {
            val readiness = mutableListOf<Boolean>()
            authority.homeSelectionObserver = { _, observed -> readiness += (observed != null) }
            val manager = register(arrayOf(wifi, cell))
            ready(wifi, "10.77.10.54")
            assertEquals(listOf(false), readiness)

            every { manager.allNetworks } returns arrayOf(wifi)
            advanceTimeBy(STARTUP_NETWORK_GRACE_MS)
            runCurrent()

            assertEquals(listOf(false, true), readiness)
            advanceTimeBy(10_000)
            verify(exactly = 2) { manager.allNetworks }
        }

    @Test
    @Suppress("DEPRECATION")
    fun `should fail closed after the startup grace when a matching network stays silent`() =
        runTest {
            val readiness = mutableListOf<Boolean>()
            authority.homeSelectionObserver = { _, observed -> readiness += (observed != null) }
            val manager = register(arrayOf(wifi, cell))
            ready(wifi, "10.77.10.54")

            advanceTimeBy(STARTUP_NETWORK_GRACE_MS)
            runCurrent()

            verify(exactly = 2) { manager.allNetworks }
            assertEquals(listOf(false), readiness)
            assertNull(authority.ownSnapshot())
            assertEquals(0L, authority.failureToken(), "silence is not a complete DNS tie")
            assertEquals(LocalSocketPreparation.STALE, authority.prepareOwn(7, 1L))
            verify(exactly = 0) { protect(any()) }

            ready(cell, "10.77.10.55")
            assertEquals(listOf(false, false), readiness)
            assertTrue(authority.failureToken() > 0, "complete tie has reply-only authority")
            authority.onLost(cell)
            assertEquals(listOf(false, false, true), readiness)
        }
}
