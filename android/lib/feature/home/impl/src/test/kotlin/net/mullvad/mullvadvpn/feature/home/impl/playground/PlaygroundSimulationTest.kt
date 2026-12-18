package net.mullvad.mullvadvpn.feature.home.impl.playground

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotState
import net.mullvad.mullvadvpn.feature.home.impl.connect.mascotFor
import net.mullvad.mullvadvpn.feature.home.impl.connect.mullvadStatus
import net.mullvad.mullvadvpn.feature.home.impl.connect.wireGuardStatus
import net.mullvad.mullvadvpn.feature.home.impl.playground.PreviewLink.Blocked
import net.mullvad.mullvadvpn.feature.home.impl.playground.PreviewLink.Connected
import net.mullvad.mullvadvpn.feature.home.impl.playground.PreviewLink.Connecting
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

@OptIn(ExperimentalCoroutinesApi::class)
class PlaygroundSimulationTest {
    @Test
    fun `should toggle one tunnel without clearing the other`() = runTest {
        val sim = PlaygroundSimulation(backgroundScope)
        sim.select(PreviewPreset.WireGuardConnected)
        sim.select(PreviewPreset.MullvadConnected)
        assertEquals(
            PreviewConnections(PreviewLink.Connected, PreviewLink.Connected),
            sim.state.value.connections,
        )
        sim.select(PreviewPreset.MullvadConnected)
        assertEquals(PreviewConnections(wireGuard = Connected), sim.state.value.connections)
        sim.select(PreviewPreset.WireGuardConnected)
        assertEquals(PreviewConnections(), sim.state.value.connections)
    }

    @Test
    fun `should replace only the selected tunnel and preserve its peer timer`() = runTest {
        val sim = PlaygroundSimulation(backgroundScope)
        sim.setConnectingSeconds(0.5f)
        sim.toggle(PreviewTunnel.Mullvad, true)
        sim.toggle(PreviewTunnel.WireGuard, true)
        runCurrent()
        sim.select(PreviewPreset.WireGuardConnected)
        sim.select(PreviewPreset.WireGuardError)
        assertEquals(
            PreviewConnections(PreviewLink.Connecting, PreviewLink.Blocked),
            sim.state.value.connections,
        )
        advanceTimeBy(500)
        runCurrent()
        assertEquals(
            PreviewConnections(PreviewLink.Connected, PreviewLink.Blocked),
            sim.state.value.connections,
        )
    }

    @Test
    fun `every preview option should toggle its own link and report whether it is active`() {
        val options =
            mapOf(
                PreviewPreset.MullvadConnecting to PreviewConnections(mullvad = Connecting),
                PreviewPreset.MullvadConnected to PreviewConnections(mullvad = Connected),
                PreviewPreset.MullvadBlocked to PreviewConnections(mullvad = Blocked),
                PreviewPreset.WireGuardConnecting to PreviewConnections(wireGuard = Connecting),
                PreviewPreset.WireGuardConnected to PreviewConnections(wireGuard = Connected),
                PreviewPreset.WireGuardError to PreviewConnections(wireGuard = Blocked),
            )
        val off = PreviewConnections()
        assertEquals(PreviewPreset.entries.toSet(), options.keys)
        for ((preset, expected) in options) {
            assertFalse(isPreviewOptionActive(off, preset))
            val on = togglePreviewOption(off, preset)
            assertEquals(expected, on)
            assertEquals(
                listOf(preset),
                PreviewPreset.entries.filter { isPreviewOptionActive(on, it) },
            )
            assertEquals(off, togglePreviewOption(on, preset))
        }
    }

    @Test
    fun `presets should hold until manually replaced`() = runTest {
        val sim = PlaygroundSimulation(backgroundScope)
        for (preset in PreviewPreset.entries) {
            sim.select(preset)
            advanceTimeBy(20_000)
            assertTrue(isPreviewOptionActive(sim.state.value.connections, preset))
            sim.select(preset)
            assertEquals(PreviewConnections(), sim.state.value.connections)
        }
    }

    @Test
    fun `should show dead flowers for the WireGuard error preset with Mullvad off`() = runTest {
        val sim = PlaygroundSimulation(backgroundScope)
        sim.select(PreviewPreset.WireGuardError)
        val state = sim.state.value
        assertEquals(PreviewConnections(wireGuard = PreviewLink.Blocked), state.connections)

        val render = state.previewConnectState()
        val profile = checkNotNull(render.wireGuard.policy).homeTunnels.single()
        val wireGuard = wireGuardStatus(profile.enabled, render.wireGuard.carrier)
        assertEquals(MainConnectionStatus.Error, wireGuard)
        val deadFlowers = MascotImage.WireGuardError
        assertEquals(
            MascotState(deadFlowers, deadFlowers),
            mascotFor(mullvadStatus(render.tunnelState), wireGuard),
        )
    }

    @Test
    fun `should render every settled combination selected through the preview chips`() = runTest {
        val rows =
            mapOf(
                null to
                    listOf(
                        MascotImage.Disconnected,
                        MascotImage.WireGuard,
                        MascotImage.WireGuardError,
                    ),
                PreviewPreset.MullvadConnected to
                    listOf(
                        MascotImage.Mullvad,
                        MascotImage.Both,
                        MascotImage.MullvadWireGuardError,
                    ),
                PreviewPreset.MullvadBlocked to
                    listOf(
                        MascotImage.Frozen,
                        MascotImage.FrozenWireGuard,
                        MascotImage.FrozenWireGuardError,
                    ),
            )
        val columns = listOf(null, PreviewPreset.WireGuardConnected, PreviewPreset.WireGuardError)
        for ((mullvad, images) in rows) {
            for ((wireGuard, image) in columns.zip(images)) {
                val sim = PlaygroundSimulation(backgroundScope)
                mullvad?.let(sim::select)
                wireGuard?.let(sim::select)
                val render = sim.state.value.previewConnectState()
                val home = checkNotNull(render.wireGuard.policy).homeTunnels.single()
                assertEquals(
                    MascotState(image, image),
                    mascotFor(
                        mullvadStatus(render.tunnelState),
                        wireGuardStatus(home.enabled, render.wireGuard.carrier),
                    ),
                    "$mullvad / $wireGuard",
                )
            }
        }
    }

    @Test
    fun `switches should connect independently and cancel when turned off`() = runTest {
        val sim = PlaygroundSimulation(backgroundScope)
        sim.setConnectingSeconds(0.5f)
        sim.toggle(PreviewTunnel.Mullvad, true)
        runCurrent()
        advanceTimeBy(249)
        sim.toggle(PreviewTunnel.WireGuard, true)
        runCurrent()
        advanceTimeBy(250)
        assertEquals(
            PreviewConnections(PreviewLink.Connecting, PreviewLink.Connecting),
            sim.state.value.connections,
        )
        advanceTimeBy(1)
        runCurrent()
        assertEquals(
            PreviewConnections(PreviewLink.Connected, PreviewLink.Connecting),
            sim.state.value.connections,
        )
        sim.toggle(PreviewTunnel.WireGuard, false)
        advanceTimeBy(500)
        assertEquals(
            PreviewConnections(mullvad = PreviewLink.Connected),
            sim.state.value.connections,
        )
    }

    @Test
    fun `auto cycle should repeat until a manual selection`() = runTest {
        val sim = PlaygroundSimulation(backgroundScope)
        sim.setConnectingSeconds(0.5f)
        sim.setAutoCycle(true)
        assertEquals(PreviewConnections(), sim.state.value.connections)
        advanceTimeBy(2000)
        runCurrent()
        assertEquals(PreviewConnections(mullvad = Connecting), sim.state.value.connections)
        advanceTimeBy(499)
        assertEquals(PreviewConnections(mullvad = Connecting), sim.state.value.connections)
        advanceTimeBy(1)
        runCurrent()
        assertEquals(PreviewConnections(mullvad = Connected), sim.state.value.connections)
        advanceTimeBy(2000)
        runCurrent()
        assertEquals(PreviewConnections(), sim.state.value.connections)
        advanceTimeBy(2000)
        runCurrent()
        assertEquals(PreviewConnections(mullvad = Connecting), sim.state.value.connections)
        sim.select(PreviewPreset.WireGuardConnected)
        advanceTimeBy(10_000)
        assertEquals(PreviewConnections(Connecting, Connected), sim.state.value.connections)
        assertFalse(sim.state.value.autoCycle)
    }

    @Test
    fun `fake policy and location should render without runtime connection data`() = runTest {
        val sim = PlaygroundSimulation(backgroundScope)
        sim.select(PreviewPreset.MullvadConnected)
        sim.select(PreviewPreset.WireGuardConnected)
        sim.setLockdown(false)
        sim.setShowStars(true)
        sim.setReduceMotion(true)
        sim.setAnimationSpeed(2f)
        val state = sim.state.value
        val render = state.previewConnectState()
        val profile = checkNotNull(render.wireGuard.policy).homeTunnels.single()
        assertEquals(MainConnectionStatus.Connected, mullvadStatus(render.tunnelState))
        assertEquals(
            MainConnectionStatus.Connected,
            wireGuardStatus(profile.enabled, render.wireGuard.carrier),
        )
        assertEquals("Stockholm", render.internetLocation?.city)
        assertEquals("playground.example", render.internetLocation?.hostname)
        assertEquals(listOf("10.4.20.0/24"), profile.routedPrefixes)
        assertEquals(false, render.wireGuard.lockdown)
        assertTrue(state.showStars)
        assertTrue(state.reduceMotion)
        assertEquals(2f, state.animationSpeed)
    }

    @Test
    fun `connecting banner should follow simulated blocking for either link`() {
        for (connections in
            listOf(
                PreviewConnections(mullvad = Connecting),
                PreviewConnections(wireGuard = Connecting),
            )) {
            assertTrue(connections.showsConnectingBanner(true))
            assertFalse(connections.showsConnectingBanner(false))
        }
        assertFalse(PreviewConnections(Connected, Connected).showsConnectingBanner(true))
    }

    @Test
    fun `delay should be bounded to the displayed slider range`() {
        assertEquals(500L, connectingMillis(0f))
        assertEquals(3250L, connectingMillis(3.25f))
        assertEquals(10_000L, connectingMillis(12f))
    }
}
