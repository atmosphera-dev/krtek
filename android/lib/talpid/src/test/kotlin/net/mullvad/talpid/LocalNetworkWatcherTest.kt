package net.mullvad.talpid

import android.net.Network
import io.mockk.mockk
import java.lang.reflect.Modifier
import java.net.InetAddress
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit.SECONDS
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import net.mullvad.talpid.model.InetNetwork
import net.mullvad.talpid.model.LocalNetworkSnapshot
import net.mullvad.talpid.model.LocalPhysicalAddress
import net.mullvad.talpid.model.LocalPhysicalNetwork
import net.mullvad.talpid.model.LocalPhysicalRoute
import org.junit.jupiter.api.Test

@OptIn(ExperimentalCoroutinesApi::class)
class LocalNetworkWatcherTest {
    @Test
    fun `should acknowledge only usable source sequences across stop and resume`() = runTest {
        val source = FakeSource()
        val pushes = mutableListOf<LocalNetworkSnapshot>()
        val watcher =
            LocalNetworkWatcher(source, backgroundScope, StandardTestDispatcher(testScheduler)) {
                _,
                value ->
                pushes += value
            }
        watcher.attach(7)
        watcher.start()
        val first = watcher.minimumUsableSequence
        runCurrent()
        assertTrue(pushes.last().observerRunning)
        assertEquals(first, pushes.last().sequence)
        assertEquals(
            first,
            watcher.minimumUsableSequence,
            "Continuous observation needs no new sample",
        )
        watcher.stop()
        watcher.start()
        val resumed = watcher.minimumUsableSequence
        assertTrue(resumed > first)
        assertTrue(pushes.last().sequence < resumed)
        runCurrent()
        assertEquals(resumed, pushes.last().sequence)
        watcher.stop()
    }

    @Test
    fun `should build complete physical records and coalesce fake callbacks`() = runTest {
        val source = FakeSource()
        val pushes = mutableListOf<LocalNetworkSnapshot>()
        val watcher =
            LocalNetworkWatcher(source, backgroundScope, StandardTestDispatcher(testScheduler)) {
                id,
                value ->
                assertEquals(7L, id)
                pushes += value
            }
        watcher.start()
        assertTrue(watcher.attach(7))
        runCurrent()
        assertEquals(1, pushes.size)
        assertTrue(pushes.single().networks.isEmpty())
        source.emit(LocalNetworkEvent.Available(9, true))
        val prefix = InetNetwork(InetAddress.getByName("192.0.2.2"), 24)
        source.emit(
            LocalNetworkEvent.Update(9) {
                it.copy(transport = 1, capabilitiesFresh = true, ssidHex = "70726976617465")
            }
        )
        source.emit(
            LocalNetworkEvent.Update(9) {
                it.copy(
                    blocked = false,
                    linksFresh = true,
                    interfaceIndex = 4,
                    addresses = arrayListOf(LocalPhysicalAddress(prefix, true)),
                    routes = arrayListOf(LocalPhysicalRoute(prefix, null, 4, 1)),
                )
            }
        )
        runCurrent()
        assertEquals(2, pushes.size)
        val network = pushes.last().networks.single()
        assertEquals(9L, network.networkHandle)
        assertEquals(1, network.transport)
        assertTrue(network.capabilitiesFresh && network.linksFresh)
        assertFalse(network.blocked)
        assertEquals(4, network.interfaceIndex)
        assertEquals(prefix, network.addresses.single().prefix)
        assertEquals(prefix, network.routes.single().destination)
        assertEquals("70726976617465", network.ssidHex)
        source.emit(LocalNetworkEvent.Lost(9))
        runCurrent()
        assertTrue(pushes.last().networks.isEmpty())
        assertEquals(listOf(1L, 2L, 3L), pushes.map { it.sequence })
        watcher.stop()
    }

    private fun wifi(handle: Long) =
        LocalNetworkEvent.Update(handle) {
            it.copy(transport = LocalNetworkWatcher.WIFI, capabilitiesFresh = true)
        }

    @Test
    fun `should read the settled physical preference while Local protect is parked`() = runTest {
        val source = FakeSource().apply { physical = mockk() }
        val watcher =
            LocalNetworkWatcher(source, backgroundScope, StandardTestDispatcher(testScheduler)) {
                _,
                _ ->
            }
        watcher.attach(1)
        watcher.start()
        source.emit(LocalNetworkEvent.Available(9, false))
        source.emit(wifi(9))
        source.emit(LocalNetworkEvent.Update(9) { it.copy(linksFresh = true) })
        assertNull(watcher.physicalNetworkHandle)
        runCurrent()
        val sequence = watcher.minimumUsableSequence

        val parked = CountDownLatch(1)
        val release = CountDownLatch(1)
        val workers = Executors.newScheduledThreadPool(2)
        try {
            val completion =
                workers.submit<Int> {
                    watcher.withCurrentNetwork(9, sequence, false) { network ->
                        LocalSocketPreparation.prepare(7, network) {
                            parked.countDown()
                            release.await()
                            false
                        }
                    }
                }
            assertTrue(parked.await(10, SECONDS), "Local protect never entered the mock")
            // Rescue the test if a regression needs the watcher lock to read the preference.
            val watchdog = workers.schedule({ release.countDown() }, 10, SECONDS)
            assertEquals(9L, watcher.physicalNetworkHandle)
            assertEquals(
                1L,
                release.count,
                "Preference read must finish before Local protect release",
            )
            watchdog.cancel(false)
            release.countDown()
            assertEquals(LocalSocketPreparation.PROTECT_FAILED, completion.get(10, SECONDS))

            source.emit(LocalNetworkEvent.Lost(9))
            assertNull(watcher.physicalNetworkHandle)
            runCurrent()
            assertNull(watcher.physicalNetworkHandle)
        } finally {
            release.countDown()
            workers.shutdownNow()
            workers.awaitTermination(10, SECONDS)
            watcher.stop()
        }
    }

    @Test
    fun `should stay pending until the networks present at start have reported`() = runTest {
        val source = FakeSource().apply { current = setOf(9, 11) }
        val pushes = mutableListOf<LocalNetworkSnapshot>()
        val watcher =
            LocalNetworkWatcher(source, backgroundScope, StandardTestDispatcher(testScheduler)) {
                _,
                value ->
                pushes += value
            }
        watcher.start()
        assertTrue(watcher.attach(1))
        runCurrent()
        source.emit(LocalNetworkEvent.Available(9, false))
        source.emit(wifi(9))
        source.emit(LocalNetworkEvent.Available(11, false))
        runCurrent()
        // An empty or partial set would read as "not on Wi-Fi" instead of pending.
        assertTrue(pushes.none { it.observerRunning })
        source.emit(wifi(11))
        runCurrent()
        assertEquals(
            listOf(9L, 11L),
            pushes.single { it.observerRunning }.networks.map { it.networkHandle },
        )
        assertTrue(pushes.single { it.observerRunning }.networks.all { it.transport == 1 })
        watcher.stop()
    }

    @Test
    fun `should not wait for an initial network that left before reporting`() = runTest {
        val source = FakeSource().apply { current = setOf(9) }
        val pushes = mutableListOf<LocalNetworkSnapshot>()
        val watcher =
            LocalNetworkWatcher(source, backgroundScope, StandardTestDispatcher(testScheduler)) {
                _,
                value ->
                pushes += value
            }
        watcher.start()
        watcher.attach(1)
        runCurrent()
        assertTrue(pushes.none { it.observerRunning })
        source.current = setOf(12)
        source.emit(LocalNetworkEvent.Available(12, false))
        source.emit(wifi(12))
        runCurrent()
        assertEquals(listOf(12L), pushes.last().networks.map { it.networkHandle })
        assertTrue(pushes.last().observerRunning)
        watcher.stop()
    }

    @Test
    fun `should publish Local state when a startup member disappears without callbacks`() =
        runTest {
            val source = FakeSource().apply { current = setOf(9) }
            val pushes = mutableListOf<LocalNetworkSnapshot>()
            val watcher =
                LocalNetworkWatcher(
                    source,
                    backgroundScope,
                    StandardTestDispatcher(testScheduler),
                ) { _, value ->
                    pushes += value
                }
            watcher.start()
            assertTrue(watcher.attach(1))
            runCurrent()
            assertTrue(pushes.none { it.observerRunning })

            source.current = emptySet()
            advanceTimeBy(STARTUP_NETWORK_GRACE_MS)
            runCurrent()

            assertTrue(pushes.last().observerRunning)
            assertTrue(pushes.last().networks.isEmpty())
            watcher.stop()
        }

    @Test
    fun `should revoke the old record and wait again after an access change`() = runTest {
        val source = FakeSource().apply { current = setOf(9) }
        val pushes = mutableListOf<LocalNetworkSnapshot>()
        val watcher =
            LocalNetworkWatcher(source, backgroundScope, StandardTestDispatcher(testScheduler)) {
                _,
                value ->
                pushes += value
            }
        watcher.start()
        watcher.attach(1)
        source.emit(LocalNetworkEvent.Available(9, false))
        source.emit(wifi(9))
        runCurrent()
        assertTrue(pushes.last().observerRunning && pushes.last().networks.size == 1)
        source.access = source.access.copy(background = false)
        source.changed()
        runCurrent()
        // Fresh access needs fresh networks: no empty running record in between.
        assertFalse(pushes.last().observerRunning)
        assertEquals(listOf(true, true), source.flags)
        source.emit(LocalNetworkEvent.Available(9, false))
        source.emit(wifi(9))
        runCurrent()
        assertTrue(pushes.last().observerRunning)
        assertEquals(listOf(9L), pushes.last().networks.map { it.networkHandle })
        assertFalse(pushes.last().backgroundReady)
        watcher.stop()
    }

    @Test
    fun `should omit names without identity access but retain physical records`() = runTest {
        for (access in
            listOf(
                LocalIdentityAccess(true, false, true, true, true),
                LocalIdentityAccess(true, true, false, true, true),
                LocalIdentityAccess(true, true, true, false, true),
                LocalIdentityAccess(true, true, true, true, false),
            )) {
            val source = FakeSource(access)
            val pushes = mutableListOf<LocalNetworkSnapshot>()
            val watcher =
                LocalNetworkWatcher(
                    source,
                    backgroundScope,
                    StandardTestDispatcher(testScheduler),
                ) { _, value ->
                    pushes += value
                }
            watcher.start()
            watcher.attach(1)
            source.emit(LocalNetworkEvent.Available(9, false))
            source.emit(LocalNetworkEvent.Update(9) { it.copy(transport = 1, ssidHex = "6162") })
            runCurrent()
            assertTrue(pushes.last().localReady)
            assertEquals(1, pushes.last().networks.size)
            assertNull(pushes.last().networks.single().ssidHex)
            watcher.stop()
        }
    }

    @Test
    fun `should reregister on permission refresh and ignore stale callbacks`() = runTest {
        val source = FakeSource()
        val pushes = mutableListOf<LocalNetworkSnapshot>()
        val watcher =
            LocalNetworkWatcher(source, backgroundScope, StandardTestDispatcher(testScheduler)) {
                _,
                value ->
                pushes += value
            }
        watcher.start()
        watcher.attach(1)
        val oldCallback = source.event
        source.access = source.access.copy(fine = false)
        source.changed()
        runCurrent()
        assertEquals(listOf(true, false), source.flags)
        oldCallback(LocalNetworkEvent.Available(9, false))
        runCurrent()
        assertTrue(pushes.last().networks.isEmpty())
        assertFalse(pushes.last().fineReady)
        source.access = source.access.copy(fine = true)
        source.changed()
        runCurrent()
        assertEquals(listOf(true, false, true), source.flags)
        assertTrue(pushes.last().networks.isEmpty())
        watcher.stop()
    }

    @Test
    fun `should restart after stop with increasing sequence and inert old registration`() =
        runTest {
            val source = FakeSource()
            val pushes = mutableListOf<Pair<Long, LocalNetworkSnapshot>>()
            val watcher =
                LocalNetworkWatcher(
                    source,
                    backgroundScope,
                    StandardTestDispatcher(testScheduler),
                ) { id, value ->
                    pushes += id to value
                }
            watcher.start()
            assertTrue(watcher.attach(1))
            assertFalse(watcher.attach(2))
            runCurrent()
            assertFalse(watcher.detach(2))
            assertTrue(watcher.detach(1))
            source.emit(LocalNetworkEvent.Available(9, false))
            runCurrent()
            assertEquals(1, pushes.size)
            val oldCallback = source.event
            watcher.stop()
            assertTrue(watcher.attach(2))
            assertTrue(watcher.detach(2))
            watcher.start()
            oldCallback(LocalNetworkEvent.Available(10, false))
            assertTrue(watcher.attach(2))
            runCurrent()
            assertEquals(
                listOf(1L, 2L),
                pushes.filter { it.second.observerRunning }.map { it.first },
            )
            assertTrue(pushes.last().second.sequence > pushes.first().second.sequence)
            assertTrue(pushes.last().second.networks.isEmpty())
            watcher.stop()
        }

    @Test
    fun `should disable only the watcher on subscription failure`() = runTest {
        val source = FakeSource().apply { fail = true }
        val pushes = mutableListOf<LocalNetworkSnapshot>()
        val watcher =
            LocalNetworkWatcher(source, backgroundScope, StandardTestDispatcher(testScheduler)) {
                _,
                value ->
                pushes += value
            }
        watcher.start()
        assertTrue(watcher.attach(1))
        assertEquals(1, source.stops)
        runCurrent()
        assertFalse(pushes.single().observerRunning)
        watcher.stop()
    }

    @Test
    fun `should observe only while policy or editor demands Local state`() = runTest {
        val source = FakeSource()
        val pushes = mutableListOf<LocalNetworkSnapshot>()
        val watcher =
            LocalNetworkWatcher(source, backgroundScope, StandardTestDispatcher(testScheduler)) {
                _,
                value ->
                pushes += value
            }
        val demand = LocalNetworkDemand { if (it) watcher.start() else watcher.stop() }
        assertTrue(watcher.attach(1))
        demand.policy(false)
        demand.editor(false)
        runCurrent()
        assertEquals(0, source.accessReads)
        assertEquals(0, source.identityReads)
        assertTrue(source.flags.isEmpty())
        assertFalse(pushes.last().observerRunning)
        demand.policy(true)
        runCurrent()
        assertEquals(1, source.flags.size)
        demand.editor(true)
        demand.policy(false)
        assertEquals(1, source.flags.size)
        assertTrue(pushes.last().observerRunning)
        source.failStop = true
        demand.editor(false)
        assertFalse(pushes.last().observerRunning)
        val reads = source.accessReads to source.identityReads
        source.changed()
        runCurrent()
        assertEquals(reads, source.accessReads to source.identityReads)
    }

    @Test
    fun `should reject stale callbacks and require fresh state after demand resumes`() = runTest {
        val source = FakeSource()
        val pushes = mutableListOf<LocalNetworkSnapshot>()
        val watcher =
            LocalNetworkWatcher(source, backgroundScope, StandardTestDispatcher(testScheduler)) {
                _,
                value ->
                pushes += value
            }
        assertTrue(watcher.attach(7))
        watcher.start()
        source.emit(LocalNetworkEvent.Available(9, false))
        runCurrent()
        val old = source.event
        val oldSequence = pushes.last().sequence
        source.onStop = { assertFalse(pushes.last().observerRunning) }
        watcher.stop()
        assertEquals(
            LocalSocketPreparation.INACTIVE,
            watcher.withCurrentNetwork(9, oldSequence, false) { error("stopped authority") },
        )
        old(LocalNetworkEvent.Update(9) { error("stopped callback read identity") })
        watcher.start()
        old(LocalNetworkEvent.Available(99, false))
        old(LocalNetworkEvent.Update(9) { error("old epoch read identity") })
        runCurrent()
        assertTrue(pushes.last().networks.isEmpty())
        assertTrue(pushes.last().sequence > oldSequence)
        assertTrue(source.flags.size == 2)
        source.onStop = {}
        watcher.stop()
    }

    @Test
    fun `should preserve JNI names and field getter types`() {
        val service = TalpidVpnService::class.java
        for (name in listOf("attachLocalNetwork", "detachLocalNetwork")) {
            assertEquals(
                Boolean::class.javaPrimitiveType,
                service.getDeclaredMethod(name, Long::class.javaPrimitiveType).returnType,
            )
        }
        val published =
            LocalNetworkBridge::class
                .java
                .getDeclaredMethod(
                    "published",
                    Long::class.javaPrimitiveType,
                    LocalNetworkSnapshot::class.java,
                )
        assertTrue(Modifier.isNative(published.modifiers))
        assertTrue(Modifier.isStatic(published.modifiers))
        assertEquals(Void.TYPE, published.returnType)
        assertEquals(
            Boolean::class.javaPrimitiveType,
            service
                .getDeclaredMethod(
                    "setLocalNetworkPolicyDemand",
                    Long::class.javaPrimitiveType,
                    Long::class.javaPrimitiveType,
                    Boolean::class.javaPrimitiveType,
                )
                .returnType,
        )
        assertEquals(
            Long::class.javaPrimitiveType,
            LocalNetworkSnapshot::class.java.getDeclaredMethod("getSequence").returnType,
        )
        assertEquals(
            ArrayList::class.java,
            LocalNetworkSnapshot::class.java.getDeclaredMethod("getNetworks").returnType,
        )
        assertNotNull(LocalPhysicalNetwork::class.java.getDeclaredMethod("getSsidHex"))
        assertNotNull(LocalPhysicalAddress::class.java.getDeclaredMethod("getPrefix"))
        assertNotNull(LocalPhysicalRoute::class.java.getDeclaredMethod("getDestination"))
        // jnix derives these getter names/signatures at runtime, outside compiler checking.
        assertGetters(LocalNetworkSnapshot::class.java, Long::class.javaPrimitiveType!!, "Sequence")
        assertGetters(
            LocalNetworkSnapshot::class.java,
            Boolean::class.javaPrimitiveType!!,
            "ObserverRunning",
            "LocalReady",
            "FineReady",
            "BackgroundReady",
            "LocationEnabled",
            "LocationAllowed",
        )
        assertGetters(LocalNetworkSnapshot::class.java, ArrayList::class.java, "Networks")
        assertGetters(
            LocalPhysicalNetwork::class.java,
            Long::class.javaPrimitiveType!!,
            "NetworkHandle",
        )
        assertGetters(
            LocalPhysicalNetwork::class.java,
            Int::class.javaPrimitiveType!!,
            "Transport",
            "InterfaceIndex",
        )
        assertGetters(
            LocalPhysicalNetwork::class.java,
            Boolean::class.javaPrimitiveType!!,
            "CapabilitiesFresh",
            "LinksFresh",
            "Blocked",
        )
        assertGetters(
            LocalPhysicalNetwork::class.java,
            ArrayList::class.java,
            "Addresses",
            "Routes",
        )
        assertGetters(LocalPhysicalNetwork::class.java, String::class.java, "SsidHex")
        assertGetters(LocalPhysicalAddress::class.java, InetNetwork::class.java, "Prefix")
        assertGetters(
            LocalPhysicalAddress::class.java,
            Boolean::class.javaPrimitiveType!!,
            "Usable",
        )
        assertGetters(LocalPhysicalRoute::class.java, InetNetwork::class.java, "Destination")
        assertGetters(LocalPhysicalRoute::class.java, InetAddress::class.java, "Gateway")
        assertGetters(
            LocalPhysicalRoute::class.java,
            Int::class.javaPrimitiveType!!,
            "InterfaceIndex",
            "RouteType",
        )
        assertGetters(InetNetwork::class.java, InetAddress::class.java, "Address")
        assertGetters(InetNetwork::class.java, Short::class.javaPrimitiveType!!, "PrefixLength")
    }

    private fun assertGetters(type: Class<*>, result: Class<*>, vararg names: String) {
        names.forEach { assertEquals(result, type.getDeclaredMethod("get$it").returnType) }
    }

    @Test
    fun `should preserve exact identity bytes and redact record diagnostics`() {
        assertEquals("206e616d6520", platformSsid("\" name \"")?.encodedBytes())
        assertEquals("ff0080", platformSsid("ff0080")?.encodedBytes())
        for (value in listOf(null, "<unknown ssid>", "", "\"\"", "xyz", "0")) assertNull(
            platformSsid(value)
        )
        val prefix = InetNetwork(InetAddress.getByName("192.0.2.2"), 24)
        val address = LocalPhysicalAddress(prefix, true)
        val route = LocalPhysicalRoute(prefix, prefix.address, 4, 1)
        val network =
            LocalPhysicalNetwork(
                9,
                ssidHex = "736563726574",
                addresses = arrayListOf(address),
                routes = arrayListOf(route),
            )
        val snapshot =
            LocalNetworkSnapshot(1, true, true, true, true, true, true, arrayListOf(network))
        val diagnostics = listOf(address, route, network, snapshot).joinToString()
        for (secret in listOf("192.0.2.2", "736563726574", "secret")) assertFalse(
            diagnostics.contains(secret)
        )
    }

    private class FakeSource(
        var access: LocalIdentityAccess = LocalIdentityAccess(true, true, true, true, true)
    ) : LocalNetworkSource {
        var event: (LocalNetworkEvent) -> Unit = {}
        var changed: () -> Unit = {}
        val flags = mutableListOf<Boolean>()
        var stops = 0
        var fail = false
        var failStop = false
        var accessReads = 0
        var identityReads = 0
        var onStop: () -> Unit = {}
        var current = emptySet<Long>()
        var physical: Network? = null

        override fun readAccess(): LocalIdentityAccess {
            accessReads++
            return access
        }

        override fun network(handle: Long): Network? = physical

        override fun start(
            includeLocation: Boolean,
            onEvent: (LocalNetworkEvent) -> Unit,
            onAccessChanged: () -> Unit,
        ) {
            if (fail) throw SecurityException()
            flags += includeLocation
            event = onEvent
            changed = onAccessChanged
        }

        override fun currentNetworks(): Set<Long> = current

        override fun stop() {
            onStop()
            stops++
            if (failStop) throw SecurityException()
        }

        override fun withLegacyIdentity(
            networks: List<LocalPhysicalNetwork>,
            allowed: Boolean,
        ): List<LocalPhysicalNetwork> {
            identityReads++
            return networks
        }

        fun emit(value: LocalNetworkEvent) = event(value)
    }
}
