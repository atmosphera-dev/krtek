package net.mullvad.talpid

import android.content.Intent
import android.content.ServiceConnection
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.LinkAddress
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.RouteInfo
import android.net.VpnService
import android.os.Build
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.os.Process
import arrow.core.right
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkConstructor
import io.mockk.mockkStatic
import io.mockk.slot
import io.mockk.spyk
import io.mockk.unmockkAll
import io.mockk.verify
import java.net.InetAddress
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import net.mullvad.mullvadvpn.lib.common.util.prepareVpnSafe
import net.mullvad.mullvadvpn.lib.model.Prepared
import net.mullvad.talpid.model.CaptureHandoverResult
import net.mullvad.talpid.model.CaptureNetworkObservation
import net.mullvad.talpid.model.CreateTunResult
import net.mullvad.talpid.model.InetNetwork
import net.mullvad.talpid.model.TunConfig
import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test

class LocalCaptureServiceTest {
    private lateinit var service: TalpidVpnService
    private lateinit var descriptor: ParcelFileDescriptor
    private val connectivity = mockk<ConnectivityManager>(relaxed = true)
    private val callbacks = mutableListOf<ConnectivityManager.NetworkCallback>()
    private val publications = mutableListOf<Triple<Long, Long, CaptureNetworkObservation>>()
    private val sdkField = Build.VERSION::class.java.getDeclaredField("SDK_INT")
    private var oldSdk = 0
    private val config =
        TunConfig(
            arrayListOf(ip("10.64.0.2"), ip("fd42::2")),
            arrayListOf(ip("10.64.0.1"), ip("fd42::1")),
            arrayListOf(InetNetwork(ip("0.0.0.0"), 0), InetNetwork(ip("::"), 0)),
            arrayListOf("example.excluded"),
            1420,
        )

    @BeforeEach
    fun setup() {
        // Stage only the JVM's platform constant, then restore it after each test.
        // The SDK jar retains a final field, so ordinary Field.setInt cannot set it.
        oldSdk = sdkField.getInt(null)
        setSdk(Build.VERSION_CODES.TIRAMISU)
        mockkStatic("net.mullvad.mullvadvpn.lib.common.util.VpnServiceUtilsKt")
        mockkStatic(Looper::class)
        mockkStatic(Process::class)
        mockkStatic(ParcelFileDescriptor::class)
        every { ParcelFileDescriptor.adoptFd(any()) } throws
            AssertionError("native-owned fd adopted twice")
        every { Looper.getMainLooper() } returns mockk()
        every { Process.myUid() } returns UID
        service = spyk(TalpidVpnService())
        service.connectivityListener = mockk(relaxed = true)
        every { service.prepareVpnSafe() } returns Prepared.right()
        every { service.getSystemService(ConnectivityManager::class.java) } returns connectivity
        every { service.getSystemService(android.content.Context.CONNECTIVITY_SERVICE) } returns
            connectivity
        mockkConstructor(VpnService.Builder::class)
        val builder = mockk<VpnService.Builder>(relaxed = true)
        every { anyConstructed<VpnService.Builder>().setMtu(any()) } returns builder
        every { anyConstructed<VpnService.Builder>().setBlocking(any()) } returns builder
        every { anyConstructed<VpnService.Builder>().setMetered(any()) } returns builder
        every { anyConstructed<VpnService.Builder>().addAddress(any<InetAddress>(), any()) } returns
            builder
        every { anyConstructed<VpnService.Builder>().addAddress(any<String>(), any()) } returns
            builder
        every { anyConstructed<VpnService.Builder>().addRoute(any<InetAddress>(), any()) } returns
            builder
        every { anyConstructed<VpnService.Builder>().addDnsServer(any<InetAddress>()) } returns
            builder
        every { anyConstructed<VpnService.Builder>().addDisallowedApplication(any()) } returns
            builder
        descriptor = mockk<ParcelFileDescriptor>()
        every { anyConstructed<VpnService.Builder>().establish() } returns descriptor
        every { descriptor.fd } returns 7
        every { descriptor.detachFd() } returns 7
        every { descriptor.close() } returns Unit
        mockkConstructor(NetworkRequest.Builder::class)
        val requestBuilder = mockk<NetworkRequest.Builder>()
        every { anyConstructed<NetworkRequest.Builder>().removeCapability(any()) } returns
            requestBuilder
        every { requestBuilder.addTransportType(any()) } returns requestBuilder
        every { requestBuilder.build() } returns mockk()
        val callback = slot<ConnectivityManager.NetworkCallback>()
        every {
            connectivity.registerNetworkCallback(any<NetworkRequest>(), capture(callback))
        } answers
            {
                callbacks += callback.captured
                // Keep the actual service-created observer and all callback logic.
                // This JVM cannot execute Android JNI; capture its existing injected
                // publication closure at the same boundary as the observer unit tests.
                val observers =
                    checkNotNull(
                        TalpidVpnService::class
                            .java
                            .getDeclaredField("captureObservers")
                            .apply { isAccessible = true }
                            .get(service)
                    )
                        as Map<*, *>
                val observer = checkNotNull(observers.values.last())
                val publish: (Long, Long, CaptureNetworkObservation) -> Unit =
                    { registration, generation, observation ->
                        publications += Triple(registration, generation, observation)
                    }
                LocalCaptureNetworkObserver::class
                    .java
                    .getDeclaredField("publish")
                    .apply { isAccessible = true }
                    .set(observer, publish)
            }
        assertTrue(service.attachCaptureNetwork(9))
    }

    @AfterEach
    fun cleanup() {
        unmockkAll()
        setSdk(oldSdk)
    }

    @Test
    fun `should refuse stale capture opens and handovers once teardown begins`() {
        assertTrue(service.openLocalFrontend(11, arrayOf("10.0.2.2/32")) is CreateTunResult.Success)
        service.beginServiceTeardown()
        assertEquals(
            CaptureHandoverResult(CreateTunResult.EstablishError, false),
            service.handoverSecuredFrontend(11, 12, config),
        )
        service.finishLocalFrontend(11)
        assertEquals(CreateTunResult.EstablishError, service.openSecuredFrontend(13, config))
        assertEquals(CreateTunResult.EstablishError, service.openTun(config))
        verify(exactly = 1) { anyConstructed<VpnService.Builder>().establish() }
    }

    @Test
    fun `should keep one service binding across capture profile changes and empty gaps`() {
        mockkConstructor(Intent::class)
        every { anyConstructed<Intent>().setAction(any()) } returns mockk()
        val hold = slot<ServiceConnection>()
        every { service.bindService(any<Intent>(), capture(hold), any<Int>()) } returns true
        every { service.unbindService(any()) } returns Unit
        var unregistered = 0
        every {
            connectivity.unregisterNetworkCallback(any<ConnectivityManager.NetworkCallback>())
        } answers
            {
                assertTrue(firstArg<ConnectivityManager.NetworkCallback>() in callbacks)
                unregistered++
            }

        val cycles = 128
        assertTrue(service.setCaptureServiceLifetime(true))
        repeat(cycles) { iteration ->
            val generation = 11L + 2 * iteration
            assertTrue(service.setCaptureServiceLifetime(true))
            assertEquals(
                CreateTunResult.Success(7),
                service.openSecuredFrontend(generation, config),
            )
            assertEquals(
                CaptureHandoverResult(CreateTunResult.Success(7), false),
                service.handoverSecuredFrontend(
                    generation,
                    generation + 1,
                    config.copy(mtu = 1280),
                ),
            )
            assertEquals(2, callbacks.size - unregistered)
            service.finishLocalFrontend(generation)
            service.finishLocalFrontend(generation + 1)
            assertEquals(0, callbacks.size - unregistered)
            assertFalse(service.isLocalFrontendActive())
        }
        verify(exactly = 0) { service.unbindService(any()) }
        verify(exactly = 1) { service.bindService(any<Intent>(), any(), any<Int>()) }
        verify(exactly = cycles * 2) { anyConstructed<VpnService.Builder>().establish() }
        assertEquals(cycles * 2, callbacks.toSet().size)
        for (callback in callbacks) {
            verify(exactly = 1) { connectivity.unregisterNetworkCallback(callback) }
        }
        assertTrue(service.setCaptureServiceLifetime(false))
        assertTrue(service.setCaptureServiceLifetime(false))
        verify(exactly = 1) { service.unbindService(hold.captured) }
    }

    private fun setSdk(value: Int) {
        val type = Class.forName("sun.misc.Unsafe")
        val unsafe = type.getDeclaredField("theUnsafe").apply { isAccessible = true }.get(null)
        val base =
            type
                .getMethod("staticFieldBase", java.lang.reflect.Field::class.java)
                .invoke(unsafe, sdkField)
        val offset =
            type
                .getMethod("staticFieldOffset", java.lang.reflect.Field::class.java)
                .invoke(unsafe, sdkField)
        type
            .getMethod(
                "putIntVolatile",
                Any::class.java,
                Long::class.javaPrimitiveType,
                Int::class.javaPrimitiveType,
            )
            .invoke(unsafe, base, offset, value)
        assertEquals(value, sdkField.getInt(null))
    }

    @Test
    fun `should count actual Builder entries rather than rejected requests or finished epochs`() {
        val before = TalpidVpnService.builderEstablishAttempts()
        assertEquals(CreateTunResult.EstablishError, service.openLocalFrontend(10, emptyArray()))
        assertEquals(before, TalpidVpnService.builderEstablishAttempts())
        assertEquals(
            CreateTunResult.Success(7),
            service.openLocalFrontend(11, arrayOf("10.0.2.2/32")),
        )
        assertEquals(before + 1, TalpidVpnService.builderEstablishAttempts())
        // A second open is refused while the first generation still owns capture.
        assertEquals(CreateTunResult.EstablishError, service.openSecuredFrontend(12, config))
        assertEquals(before + 1, TalpidVpnService.builderEstablishAttempts())
        service.finishLocalFrontend(11)
        assertEquals(CreateTunResult.Success(7), service.openSecuredFrontend(12, config))
        assertEquals(before + 2, TalpidVpnService.builderEstablishAttempts())
        service.finishLocalFrontend(12)
        assertEquals(before + 2, TalpidVpnService.builderEstablishAttempts())
    }

    @Test
    fun `should configure assigned capture exactly without synthetic fields or Native cache`() {
        assertEquals(CreateTunResult.Success(7), service.openSecuredFrontend(11, config))
        config.addresses.forEach {
            verify(exactly = 1) {
                anyConstructed<VpnService.Builder>()
                    .addAddress(it, if (it.address.size == 4) 32 else 128)
            }
        }
        config.routes.forEach {
            verify(exactly = 1) {
                anyConstructed<VpnService.Builder>().addRoute(it.address, it.prefixLength.toInt())
            }
        }
        config.dnsServers.forEach {
            verify(exactly = 1) { anyConstructed<VpnService.Builder>().addDnsServer(it) }
        }
        verify(exactly = 1) { anyConstructed<VpnService.Builder>().setMtu(1420) }
        verify(exactly = 1) {
            anyConstructed<VpnService.Builder>().addDisallowedApplication("example.excluded")
        }
        verify(exactly = 0) {
            anyConstructed<VpnService.Builder>().addAddress(any<String>(), any())
        }
        verify(exactly = 0) { anyConstructed<VpnService.Builder>().addDnsServer(any<String>()) }
        verify(exactly = 0) { anyConstructed<VpnService.Builder>().allowBypass() }
        assertEquals(CreateTunResult.EstablishError, service.openTun(config))
        assertEquals(CreateTunResult.EstablishError, service.openSecuredFrontend(12, config))
        // Native cache invalidation cannot invent a capture observation or change ownership.
        service.closeTun()
        assertTrue(service.isLocalFrontendActive())
        assertTrue(publications.isEmpty())
        service.finishLocalFrontend(11)
        assertFalse(service.isLocalFrontendActive())
    }

    @Test
    fun `should push only the fd bound generation and ignore replaced callbacks after cache clearing`() {
        assertEquals(CreateTunResult.Success(7), service.openSecuredFrontend(11, config))
        val old = callbacks.single()
        val network = network(HANDLE)
        old.onAvailable(network)
        old.onLinkPropertiesChanged(network, links("tun7"))
        old.onCapabilitiesChanged(network, capabilities(UID))
        assertTrue(publications.isEmpty())
        assertFalse(service.bindLocalFrontend(10, "tun7"))
        assertTrue(service.bindLocalFrontend(11, "tun7"))
        val pushed = publications.single()
        assertEquals(9L, pushed.first)
        assertEquals(11L, pushed.second)
        assertEquals(HANDLE, pushed.third.networkHandle)
        assertEquals("257", pushed.third.network)
        assertEquals(UID, pushed.third.ownerUid)
        assertEquals("tun7", pushed.third.interfaceName)
        assertEquals(config.addresses, pushed.third.addresses.map { it.address })
        assertEquals(config.dnsServers, pushed.third.dnsServers)
        assertEquals(config.routes, pushed.third.routes.map { it.destination })
        assertTrue(pushed.third.routes.all { it.routeType == 1 })
        assertEquals(config.mtu, pushed.third.mtu)
        assertTrue(pushed.third.fresh)
        val foreign = network(HANDLE + 1)
        old.onAvailable(foreign)
        old.onCapabilitiesChanged(foreign, capabilities(UID))
        old.onLinkPropertiesChanged(foreign, links("tun7"))
        assertEquals(1, publications.size)
        service.finishLocalFrontend(11)
        assertTrue(publications.last().third.lost)
        val count = publications.size
        assertEquals(CreateTunResult.Success(7), service.openSecuredFrontend(12, config))
        service.closeTun()
        old.onCapabilitiesChanged(network, capabilities(UID))
        old.onLinkPropertiesChanged(network, links("tun7"))
        assertEquals(count, publications.size)
        assertFalse(service.bindLocalFrontend(11, "tun7"))
        assertTrue(service.bindLocalFrontend(12, "tun7"))
        val current = callbacks.last()
        current.onAvailable(foreign)
        current.onCapabilitiesChanged(foreign, capabilities(UID + 1))
        current.onLinkPropertiesChanged(foreign, links("tun7"))
        assertEquals(count, publications.size)
        current.onCapabilitiesChanged(foreign, capabilities(UID))
        assertEquals(12L, publications.last().second)
        assertEquals(HANDLE + 1, publications.last().third.networkHandle)
        current.onLost(foreign)
        assertTrue(publications.last().third.lost)
        service.finishLocalFrontend(12)
    }

    @Test
    fun `should retain missing exclusions across Partial Managed and upstream establishments`() {
        val excluded = arrayListOf("example.first", "example.missing", "example.last")
        val stored = config.copy(excludedPackages = excluded)
        var missing = true
        every { anyConstructed<VpnService.Builder>().addDisallowedApplication(any()) } answers
            {
                if (firstArg<String>() == "example.missing" && missing)
                    throw PackageManager.NameNotFoundException("uninstalled")
                mockk(relaxed = true)
            }
        every { ParcelFileDescriptor.adoptFd(7) } returns mockk(relaxed = true)
        for (reinstalled in listOf(false, true)) {
            missing = !reinstalled
            assertEquals(
                CreateTunResult.Success(7),
                service.openLocalFrontend(11, arrayOf("10.0.2.2/32"), excluded.toTypedArray()),
            )
            assertEquals(7, service.takeLocalFrontendDescriptor(11))
            assertEquals(
                CaptureHandoverResult(CreateTunResult.Success(7), false),
                service.handoverLocalFrontend(
                    11,
                    12,
                    arrayOf("10.0.2.2/32"),
                    excluded.toTypedArray(),
                ),
            )
            service.finishLocalFrontend(11)
            assertTrue(service.isLocalFrontendActive())
            service.finishLocalFrontend(12)
            verify(exactly = if (reinstalled) 6 else 0) {
                anyConstructed<VpnService.Builder>().addDnsServer(any<InetAddress>())
            }
            assertEquals(CreateTunResult.Success(7), service.openSecuredFrontend(13, stored))
            assertEquals(7, service.takeLocalFrontendDescriptor(13))
            assertEquals(
                CaptureHandoverResult(CreateTunResult.Success(7), false),
                service.handoverSecuredFrontend(13, 14, stored),
            )
            service.finishLocalFrontend(13)
            assertTrue(service.isLocalFrontendActive())
            service.finishLocalFrontend(14)
            assertFalse(service.isLocalFrontendActive())
            assertEquals(CreateTunResult.Success(7), service.openTun(stored))
            service.closeTun()
            assertEquals(listOf("example.first", "example.missing", "example.last"), excluded)
            for (app in excluded) {
                verify(exactly = if (reinstalled) 10 else 5) {
                    anyConstructed<VpnService.Builder>().addDisallowedApplication(app)
                }
            }
            verify(exactly = if (reinstalled) 10 else 5) {
                anyConstructed<VpnService.Builder>().establish()
            }
        }
        verify(exactly = 6) { descriptor.detachFd() }
        verify(exactly = 4) { descriptor.close() }
    }

    @Test
    fun `should not treat other exclusion failures as missing packages`() {
        every { anyConstructed<VpnService.Builder>().addDisallowedApplication(any()) } throws
            SecurityException("not a missing package")
        val excluded = arrayOf("example.excluded")
        assertEquals(
            CreateTunResult.EstablishError,
            service.openLocalFrontend(11, arrayOf("10.0.2.2/32"), excluded),
        )
        assertFalse(service.isLocalFrontendActive())
        assertEquals(CreateTunResult.EstablishError, service.openSecuredFrontend(11, config))
        assertFalse(service.isLocalFrontendActive())
        assertEquals(
            CreateTunResult.Success(7),
            service.openLocalFrontend(11, arrayOf("10.0.2.2/32")),
        )
        assertEquals(
            CaptureHandoverResult(CreateTunResult.EstablishError, true),
            service.handoverLocalFrontend(11, 12, arrayOf("10.0.2.2/32"), excluded),
        )
        service.finishLocalFrontend(12)
        assertEquals(
            CaptureHandoverResult(CreateTunResult.EstablishError, true),
            service.handoverSecuredFrontend(11, 13, config),
        )
        service.finishLocalFrontend(13)
        assertTrue(service.isLocalFrontendActive())
        service.finishLocalFrontend(11)
        assertFalse(service.isLocalFrontendActive())
        verify(exactly = 1) { anyConstructed<VpnService.Builder>().establish() }
    }

    @Test
    fun `should invalidate before fallible unregister and retain ownership until finish retry`() {
        assertEquals(CreateTunResult.Success(7), service.openSecuredFrontend(11, config))
        val callback = callbacks.single()
        val network = network(HANDLE)
        service.bindLocalFrontend(11, "tun7")
        callback.onAvailable(network)
        callback.onCapabilitiesChanged(network, capabilities(UID))
        callback.onLinkPropertiesChanged(network, links("tun7"))
        every {
            connectivity.unregisterNetworkCallback(any<ConnectivityManager.NetworkCallback>())
        } throws SecurityException("retry")
        assertTrue(runCatching { service.finishLocalFrontend(11) }.isFailure)
        assertTrue(publications.last().third.lost)
        assertTrue(service.isLocalFrontendActive())
        assertEquals(CreateTunResult.EstablishError, service.openSecuredFrontend(12, config))
        val count = publications.size
        callback.onLinkPropertiesChanged(network, links("tun7"))
        assertEquals(count, publications.size)
        every {
            connectivity.unregisterNetworkCallback(any<ConnectivityManager.NetworkCallback>())
        } returns Unit
        service.finishLocalFrontend(11)
        service.finishLocalFrontend(11)
        assertFalse(service.isLocalFrontendActive())
        verify(exactly = 2) {
            connectivity.unregisterNetworkCallback(any<ConnectivityManager.NetworkCallback>())
        }
    }

    @Test
    fun `should preserve full configuration fallback and Builder validation`() {
        every { anyConstructed<VpnService.Builder>().setMtu(match { it <= 0 }) } throws
            IllegalArgumentException("platform MTU validation")
        every { anyConstructed<VpnService.Builder>().addRoute(any<String>(), 0) } returns
            mockk(relaxed = true)
        every {
            anyConstructed<VpnService.Builder>()
                .addDnsServer(TalpidVpnService.FALLBACK_DUMMY_DNS_SERVER)
        } returns mockk(relaxed = true)
        for ((index, invalid) in
            listOf(
                    config.copy(addresses = arrayListOf()),
                    config.copy(addresses = arrayListOf(ip("0.0.0.0"))),
                    config.copy(routes = arrayListOf()),
                    config.copy(dnsServers = arrayListOf()),
                    config.copy(mtu = 0),
                    config.copy(mtu = -1),
                    config.copy(addresses = arrayListOf(ip("10.64.0.2"))),
                )
                .withIndex()) {
            val generation = 100L + index
            val result = service.openSecuredFrontend(generation, invalid)
            when (index) {
                4,
                5 -> assertEquals(CreateTunResult.EstablishError, result)
                3 -> {
                    assertTrue(result is CreateTunResult.Success && result.isOpen)
                    assertEquals(7, result.tunFd)
                    val applied = checkNotNull(result.appliedConfig)
                    assertEquals(
                        listOf(ip(TalpidVpnService.FALLBACK_DUMMY_DNS_SERVER)),
                        applied.dnsServers,
                    )
                    assertTrue(service.isLocalFrontendActive())
                }
                else -> {
                    assertTrue(result is CreateTunResult.InvalidIpv6Config && result.isOpen)
                    assertEquals(7, result.tunFd)
                    assertEquals(invalid.addresses, result.addresses)
                    assertEquals(1280, result.appliedConfig?.mtu)
                    assertEquals(
                        setOf(ip("172.27.1.1"), ip("fdf0:ce4a:801d::172:27:1:1")),
                        result.appliedConfig?.addresses?.toSet(),
                    )
                    assertEquals(invalid.excludedPackages, result.appliedConfig?.excludedPackages)
                    assertTrue(service.isLocalFrontendActive())
                }
            }
            service.finishLocalFrontend(generation)
            assertFalse(service.isLocalFrontendActive())
        }
        verify(exactly = 5) { anyConstructed<VpnService.Builder>().establish() }
        verify(exactly = 5) { descriptor.close() }
        verify(exactly = 0) { descriptor.detachFd() }
    }

    @Test
    fun `should finish and retry only the predecessor while successor observation stays ready`() {
        assertEquals(CreateTunResult.Success(7), service.openSecuredFrontend(11, config))
        val old = callbacks.single()
        observeNetwork(old, network(HANDLE), capabilities(UID), links("tun7"))
        assertTrue(service.bindLocalFrontend(11, "tun7"))
        assertEquals(
            CaptureHandoverResult(CreateTunResult.Success(7), false),
            service.handoverSecuredFrontend(11, 12, config),
        )
        val current = callbacks.last()
        assertTrue(current !== old)
        observeNetwork(current, network(HANDLE + 1), capabilities(UID), links("tun8"))
        assertTrue(service.bindLocalFrontend(12, "tun8"))
        assertEquals(12L, publications.last().second)
        every { connectivity.unregisterNetworkCallback(old) } throws SecurityException("retry old")
        assertTrue(runCatching { service.finishLocalFrontend(11) }.isFailure)
        assertTrue(publications.filter { it.second == 11L }.last().third.lost)
        assertTrue(publications.filter { it.second == 12L }.last().third.fresh)
        assertTrue(service.isLocalFrontendActive())
        assertEquals(CreateTunResult.EstablishError, service.openTun(config))
        assertEquals(
            CreateTunResult.EstablishError,
            service.handoverSecuredFrontend(12, 13, config).result,
        )
        verify(exactly = 2) { anyConstructed<VpnService.Builder>().establish() }
        val count = publications.size
        old.onLost(network(HANDLE))
        old.onLinkPropertiesChanged(network(HANDLE), links("tun7"))
        assertEquals(count, publications.size)
        every { connectivity.unregisterNetworkCallback(old) } returns Unit
        service.finishLocalFrontend(11)
        service.finishLocalFrontend(11)
        assertTrue(service.isLocalFrontendActive())
        assertTrue(publications.filter { it.second == 12L }.last().third.fresh)
        assertEquals(
            CreateTunResult.Success(7),
            service
                .handoverLocalFrontend(
                    12,
                    13,
                    arrayOf("10.0.2.2/32"),
                )
                .result,
        )
        service.finishLocalFrontend(12)
        service.finishLocalFrontend(11)
        assertTrue(service.isLocalFrontendActive())
        service.finishLocalFrontend(13)
        assertFalse(service.isLocalFrontendActive())
        verify(exactly = 0) { ParcelFileDescriptor.adoptFd(any()) }
    }

    @Test
    fun `should attest predecessor only before entering establish and retain failed epochs for finish`() {
        assertEquals(
            CreateTunResult.Success(7),
            service.openLocalFrontend(11, arrayOf("10.0.2.2/32")),
        )
        assertEquals(7, service.takeLocalFrontendDescriptor(11))
        every { anyConstructed<VpnService.Builder>().setMtu(any()) } throws
            IllegalArgumentException("config")
        assertEquals(
            CaptureHandoverResult(CreateTunResult.EstablishError, true),
            service.handoverLocalFrontend(11, 12, arrayOf("10.0.2.99/32")),
        )
        service.finishLocalFrontend(12)
        assertTrue(service.isLocalFrontendActive())
        every { anyConstructed<VpnService.Builder>().setMtu(any()) } returns mockk(relaxed = true)
        every { anyConstructed<VpnService.Builder>().establish() } returns null
        assertEquals(
            CaptureHandoverResult(CreateTunResult.EstablishError, false),
            service.handoverLocalFrontend(11, 13, arrayOf("10.0.2.99/32")),
        )
        assertEquals(Result.success(4), runCatching { service.prepareLocalSocket(7, 9, 1, false) })
        // Failed establish must not claim rollback just because no successor fd arrived.
        service.finishLocalFrontend(13)
        assertEquals(Result.success(4), runCatching { service.prepareLocalSocket(7, 9, 1, false) })
        assertFalse(
            service.handoverLocalFrontend(11, 14, arrayOf("10.0.2.99/32")).predecessorRetained
        )
        service.finishLocalFrontend(11)
        assertFalse(service.isLocalFrontendActive())
        verify(exactly = 2) { anyConstructed<VpnService.Builder>().establish() }
        verify(exactly = 1) { descriptor.detachFd() }
    }

    @Test
    fun `should retain successor cleanup after detach failure without closing predecessor observer`() {
        assertEquals(CreateTunResult.Success(7), service.openSecuredFrontend(11, config))
        assertEquals(7, service.takeLocalFrontendDescriptor(11))
        val old = callbacks.single()
        every { descriptor.detachFd() } throws IllegalStateException("detach ack")
        assertEquals(
            CaptureHandoverResult(CreateTunResult.Success(7), false),
            service.handoverSecuredFrontend(11, 12, config),
        )
        assertTrue(runCatching { service.takeLocalFrontendDescriptor(12) }.isFailure)
        val successor = callbacks.last()
        every { connectivity.unregisterNetworkCallback(successor) } throws
            SecurityException("retry successor")
        assertTrue(runCatching { service.finishLocalFrontend(12) }.isFailure)
        verify(exactly = 0) { connectivity.unregisterNetworkCallback(old) }
        assertTrue(service.isLocalFrontendActive())
        service.onRevoke()
        assertFalse(service.handoverSecuredFrontend(12, 13, config).predecessorRetained)
        every { connectivity.unregisterNetworkCallback(successor) } returns Unit
        service.finishLocalFrontend(12)
        assertTrue(service.isLocalFrontendActive())
        service.finishLocalFrontend(11)
        assertFalse(service.isLocalFrontendActive())
    }

    @Test
    fun `should retain failed startup observer cleanup until explicit finish retry`() {
        every { descriptor.fd } throws IllegalStateException("descriptor result")
        every {
            connectivity.unregisterNetworkCallback(any<ConnectivityManager.NetworkCallback>())
        } throws SecurityException("retry")
        assertTrue(runCatching { service.openSecuredFrontend(11, config) }.isFailure)
        verify(exactly = 1) { descriptor.close() }
        assertTrue(service.isLocalFrontendActive())
        assertFalse(service.bindLocalFrontend(11, "tun7"))
        assertEquals(CreateTunResult.EstablishError, service.openSecuredFrontend(12, config))
        assertTrue(runCatching { service.finishLocalFrontend(11) }.isFailure)
        val old = callbacks.single()
        observeNetwork(old, network(HANDLE), capabilities(UID), links("tun7"))
        assertTrue(publications.isEmpty())
        every {
            connectivity.unregisterNetworkCallback(any<ConnectivityManager.NetworkCallback>())
        } returns Unit
        service.finishLocalFrontend(11)
        assertFalse(service.isLocalFrontendActive())
        every { descriptor.fd } returns 7
        assertEquals(CreateTunResult.Success(7), service.openSecuredFrontend(12, config))
        old.onLinkPropertiesChanged(network(HANDLE), links("tun7"))
        assertTrue(publications.isEmpty())
        service.finishLocalFrontend(12)
    }

    @Test
    fun `should release observer allocated before failed descriptor detach`() {
        every { descriptor.detachFd() } throws IllegalStateException("detach")
        assertEquals(CreateTunResult.Success(7), service.openSecuredFrontend(11, config))
        assertTrue(runCatching { service.takeLocalFrontendDescriptor(11) }.isFailure)
        assertTrue(service.isLocalFrontendActive())
        service.finishLocalFrontend(11)
        assertFalse(service.isLocalFrontendActive())
        verify(exactly = 1) { descriptor.close() }
        verify(exactly = 1) {
            connectivity.unregisterNetworkCallback(any<ConnectivityManager.NetworkCallback>())
        }
        val old = callbacks.single()
        observeNetwork(old, network(HANDLE), capabilities(UID), links("tun7"))
        assertTrue(publications.isEmpty())
        service.finishLocalFrontend(11)
        verify(exactly = 1) {
            connectivity.unregisterNetworkCallback(any<ConnectivityManager.NetworkCallback>())
        }
    }

    @Test
    fun `should keep Partial independent of capture observation on every supported API`() {
        assertTrue(service.detachCaptureNetwork(9))
        for (api in listOf(28, 30, 32, 33)) {
            setSdk(api)
            assertEquals(
                CreateTunResult.Success(7),
                service.openLocalFrontend(11, arrayOf("10.0.2.2/32")),
            )
            assertEquals(7, service.takeLocalFrontendDescriptor(11))
            assertTrue(service.isLocalFrontendActive())
            assertFalse(service.bindLocalFrontend(11, "tun7"))
            assertEquals(
                CaptureHandoverResult(CreateTunResult.Success(7), false),
                service.handoverLocalFrontend(11, 12, arrayOf("10.0.2.99/32")),
            )
            assertEquals(7, service.takeLocalFrontendDescriptor(12))
            service.finishLocalFrontend(11)
            assertTrue(service.isLocalFrontendActive())
            service.finishLocalFrontend(12)
            service.finishLocalFrontend(12)
            assertFalse(service.isLocalFrontendActive())
        }
        assertTrue(callbacks.isEmpty())
        verify(exactly = 0) {
            connectivity.registerNetworkCallback(
                any<NetworkRequest>(),
                any<ConnectivityManager.NetworkCallback>(),
            )
        }
        verify(exactly = 0) {
            anyConstructed<VpnService.Builder>().addDnsServer(any<InetAddress>())
        }
        verify(exactly = 0) { anyConstructed<VpnService.Builder>().allowBypass() }
        verify(exactly = 8) { descriptor.detachFd() }
        verify(exactly = 4) { anyConstructed<VpnService.Builder>().addRoute(ip("10.0.2.2"), 32) }
        verify(exactly = 4) { anyConstructed<VpnService.Builder>().addRoute(ip("10.0.2.99"), 32) }
        verify(exactly = 8) { anyConstructed<VpnService.Builder>().setMtu(1280) }
    }

    @Test
    fun `should report the loss of an interface that nobody waits for`() {
        for (revoked in listOf(true, false)) {
            val generation = if (revoked) 11L else 12L
            assertEquals(
                CreateTunResult.Success(7),
                service.openLocalFrontend(generation, arrayOf("10.0.2.2/32")),
            )
            assertTrue(service.bindLocalFrontend(generation, "tun7"))
            observeNetwork(callbacks.last(), network(HANDLE), capabilities(UID), links("tun7"))
            assertFalse(publications.last().third.lost)
            if (revoked) service.onRevoke() else callbacks.last().onLost(network(HANDLE))
            assertEquals(generation, publications.last().second)
            assertTrue(publications.last().third.lost)
            service.finishLocalFrontend(generation)
        }
    }

    @Test
    fun `should report only public Secured properties at each supported API`() {
        for (api in listOf(28, 29, 30, 32, 33)) {
            setSdk(api)
            assertEquals(
                CreateTunResult.Success(7),
                service.openSecuredFrontend(api.toLong(), config),
            )
            val callback = callbacks.last()
            val caps = capabilities(UID)
            val lp = links("tun7")
            observeNetwork(callback, network(HANDLE), caps, lp)
            assertTrue(service.bindLocalFrontend(api.toLong(), "tun7"))
            val observation = publications.last().third
            assertEquals(api, observation.apiLevel)
            assertEquals(if (api >= 30) UID else null, observation.ownerUid)
            assertEquals(if (api >= 29) config.mtu else null, observation.mtu)
            assertTrue(observation.routes.all { it.routeType == if (api >= 33) 1 else null })
            if (api < 30) verify(exactly = 0) { caps.ownerUid }
            if (api < 29) verify(exactly = 0) { lp.mtu }
            if (api < 33) lp.routes.forEach { route -> verify(exactly = 0) { route.type } }
            service.finishLocalFrontend(api.toLong())
            assertTrue(publications.last().third.lost)
        }
    }

    @Test
    fun `should keep API exact observers isolated through Partial managed and Partial handovers`() {
        for (api in listOf(28, 30, 32, 33)) {
            setSdk(api)
            assertEquals(
                CreateTunResult.Success(7),
                service.openLocalFrontend(11, arrayOf("10.0.2.2/32")),
            )
            assertEquals(
                CaptureHandoverResult(CreateTunResult.Success(7), false),
                service.handoverSecuredFrontend(11, 12, config),
            )
            val callback = callbacks.last()
            val caps = capabilities(UID)
            val lp = links("tun8")
            observeNetwork(callback, network(HANDLE), caps, lp)
            assertTrue(service.bindLocalFrontend(12, "tun8"))
            service.finishLocalFrontend(11)
            assertTrue(service.isLocalFrontendActive())
            // The old interface ends under its own number. The feed goes by it, so this late
            // report cannot touch the new interface.
            assertEquals(11L, publications.last().second)
            assertTrue(publications.last().third.lost)
            val observation = publications.last { it.second == 12L }.third
            assertTrue(observation.fresh)
            assertEquals(api, observation.apiLevel)
            assertEquals(if (api >= 30) UID else null, observation.ownerUid)
            assertEquals(if (api >= 29) config.mtu else null, observation.mtu)
            assertTrue(observation.routes.all { it.routeType == if (api >= 33) 1 else null })
            if (api < 30) verify(exactly = 0) { caps.ownerUid }
            if (api < 29) verify(exactly = 0) { lp.mtu }
            if (api < 33) lp.routes.forEach { route -> verify(exactly = 0) { route.type } }
            assertEquals(
                CaptureHandoverResult(CreateTunResult.Success(7), false),
                service.handoverLocalFrontend(12, 13, arrayOf("10.0.2.99/32")),
            )
            service.finishLocalFrontend(12)
            assertTrue(publications.last().third.lost)
            val count = publications.size
            callback.onCapabilitiesChanged(network(HANDLE), caps)
            callback.onLinkPropertiesChanged(network(HANDLE), lp)
            assertEquals(count, publications.size)
            assertTrue(service.isLocalFrontendActive())
            service.finishLocalFrontend(13)
            assertFalse(service.isLocalFrontendActive())
        }
    }

    @Test
    fun `should retain undelivered descriptors by epoch and transfer each at most once`() {
        assertEquals(CreateTunResult.Success(7), service.openSecuredFrontend(11, config))
        verify(exactly = 0) { descriptor.detachFd() }
        verify(exactly = 0) { descriptor.close() }
        assertTrue(runCatching { service.takeLocalFrontendDescriptor(10) }.isFailure)
        assertEquals(7, service.takeLocalFrontendDescriptor(11))
        assertTrue(runCatching { service.takeLocalFrontendDescriptor(11) }.isFailure)
        verify(exactly = 1) { descriptor.detachFd() }

        val successor = mockk<ParcelFileDescriptor>()
        every { successor.fd } returns 8
        every { successor.detachFd() } returns 8
        every { successor.close() } returns Unit
        every { anyConstructed<VpnService.Builder>().establish() } returns successor
        assertEquals(
            CaptureHandoverResult(CreateTunResult.Success(8), false),
            service.handoverSecuredFrontend(11, 12, config),
        )
        service.finishLocalFrontend(11)
        verify(exactly = 0) { descriptor.close() }
        verify(exactly = 0) { successor.detachFd() }
        verify(exactly = 0) { successor.close() }
        assertTrue(service.isLocalFrontendActive())
        // Simulate loss of the open result: native never takes this descriptor.
        service.finishLocalFrontend(12)
        service.finishLocalFrontend(12)
        verify(exactly = 1) { successor.close() }
        assertTrue(runCatching { service.takeLocalFrontendDescriptor(12) }.isFailure)
        verify(exactly = 0) { ParcelFileDescriptor.adoptFd(any()) }
        assertFalse(service.isLocalFrontendActive())
    }

    @Test
    fun `should refuse descriptor transfer after predecessor replacement or service revoke`() {
        assertEquals(CreateTunResult.Success(7), service.openSecuredFrontend(11, config))
        val successor = mockk<ParcelFileDescriptor>()
        every { successor.fd } returns 8
        every { successor.detachFd() } returns 8
        every { successor.close() } returns Unit
        every { anyConstructed<VpnService.Builder>().establish() } returns successor
        assertEquals(
            CaptureHandoverResult(CreateTunResult.Success(8), false),
            service.handoverSecuredFrontend(11, 12, config),
        )
        assertTrue(runCatching { service.takeLocalFrontendDescriptor(11) }.isFailure)
        verify(exactly = 0) { descriptor.detachFd() }
        service.finishLocalFrontend(11)
        verify(exactly = 1) { descriptor.close() }
        service.onRevoke()
        assertTrue(runCatching { service.takeLocalFrontendDescriptor(12) }.isFailure)
        verify(exactly = 0) { successor.detachFd() }
        service.finishLocalFrontend(12)
        verify(exactly = 1) { successor.close() }
        assertFalse(service.isLocalFrontendActive())
    }

    private fun observeNetwork(
        callback: ConnectivityManager.NetworkCallback,
        network: Network,
        capabilities: NetworkCapabilities,
        links: LinkProperties,
    ) {
        callback.onAvailable(network)
        callback.onCapabilitiesChanged(network, capabilities)
        callback.onLinkPropertiesChanged(network, links)
    }

    private fun network(handle: Long): Network {
        val network = mockk<Network>()
        every { network.networkHandle } returns handle
        every { network.toString() } returns "257"
        return network
    }

    private fun capabilities(uid: Int) =
        mockk<NetworkCapabilities> {
            every { ownerUid } returns uid
            every { hasTransport(NetworkCapabilities.TRANSPORT_VPN) } returns true
        }

    private fun links(name: String) =
        mockk<LinkProperties> {
            every { interfaceName } returns name
            every { mtu } returns config.mtu
            every { dnsServers } returns config.dnsServers
            every { linkAddresses } returns
                config.addresses.map { address ->
                    mockk<LinkAddress> link@{
                        every { this@link.address } returns address
                        every { prefixLength } returns if (address.address.size == 4) 32 else 128
                    }
                }
            every { routes } returns
                config.routes.map { prefix ->
                    mockk<RouteInfo> {
                        every { destination } returns
                            mockk {
                                every { address } returns prefix.address
                                every { prefixLength } returns prefix.prefixLength.toInt()
                            }
                        every { gateway } returns null
                        every { `interface` } returns name
                        every { type } returns 1
                    }
                }
        }

    companion object {
        private const val UID = 10181
        private const val HANDLE = Long.MIN_VALUE + 0x1_0000_0001

        private fun ip(text: String) = InetAddress.getByName(text)
    }
}
