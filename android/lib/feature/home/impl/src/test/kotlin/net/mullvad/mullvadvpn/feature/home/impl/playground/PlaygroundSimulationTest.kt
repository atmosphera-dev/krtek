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
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

@OptIn(ExperimentalCoroutinesApi::class)
class PlaygroundSimulationTest {
    @Test
    fun `presets should hold until manually replaced`() = runTest {
        val sim = PlaygroundSimulation(backgroundScope)
        for (preset in PreviewPreset.entries) {
            sim.select(preset)
            advanceTimeBy(20_000)
            assertEquals(preset.connections, sim.state.value.connections)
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
        assertEquals(PreviewPreset.Disconnected.connections, sim.state.value.connections)
        advanceTimeBy(2000)
        runCurrent()
        assertEquals(PreviewPreset.MullvadConnecting.connections, sim.state.value.connections)
        advanceTimeBy(499)
        assertEquals(PreviewPreset.MullvadConnecting.connections, sim.state.value.connections)
        advanceTimeBy(1)
        runCurrent()
        assertEquals(PreviewPreset.MullvadConnected.connections, sim.state.value.connections)
        advanceTimeBy(2000)
        runCurrent()
        assertEquals(PreviewPreset.Disconnected.connections, sim.state.value.connections)
        advanceTimeBy(2000)
        runCurrent()
        assertEquals(PreviewPreset.MullvadConnecting.connections, sim.state.value.connections)
        sim.select(PreviewPreset.BothConnected)
        advanceTimeBy(10_000)
        assertEquals(PreviewPreset.BothConnected.connections, sim.state.value.connections)
        assertFalse(sim.state.value.autoCycle)
    }

    @Test
    fun `fake policy and location should render without runtime connection data`() = runTest {
        val sim = PlaygroundSimulation(backgroundScope)
        sim.select(PreviewPreset.BothConnected)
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
        for (preset in listOf(PreviewPreset.MullvadConnecting, PreviewPreset.WireGuardConnecting)) {
            assertTrue(preset.connections.showsConnectingBanner(true))
            assertFalse(preset.connections.showsConnectingBanner(false))
        }
        assertFalse(PreviewPreset.BothConnected.connections.showsConnectingBanner(true))
    }

    @Test
    fun `delay should be bounded to the displayed slider range`() {
        assertEquals(500L, connectingMillis(0f))
        assertEquals(3250L, connectingMillis(3.25f))
        assertEquals(10_000L, connectingMillis(12f))
    }
}
