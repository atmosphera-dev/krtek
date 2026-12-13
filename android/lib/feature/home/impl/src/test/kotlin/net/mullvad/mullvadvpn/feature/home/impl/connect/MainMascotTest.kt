package net.mullvad.mullvadvpn.feature.home.impl.connect

import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Blocked
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Blocking
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Connected
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Connecting
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Disconnected
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Disconnecting
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Error
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.Both
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.Disconnected as Idle
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.Frozen
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.Mullvad
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.WireGuard
import org.junit.jupiter.api.Test

class MainMascotTest {
    private val settled =
        mapOf(
            (Disconnected to Disconnected) to Idle,
            (Connected to Disconnected) to Mullvad,
            (Disconnected to Connected) to WireGuard,
            (Connected to Connected) to Both,
        )

    private val connecting =
        mapOf(
            (Connecting to Disconnected) to (Idle to Mullvad),
            (Disconnected to Connecting) to (Idle to WireGuard),
            (Connecting to Connecting) to (Idle to Both),
            (Connected to Connecting) to (Mullvad to Both),
            (Connecting to Connected) to (WireGuard to Both),
        )

    @Test
    fun `should pick established and destination artwork for every state`() {
        for ((links, image) in settled) {
            assertEquals(MascotState(image, image), mascotFor(links.first, links.second))
        }
        for ((links, images) in connecting) {
            assertEquals(
                MascotState(images.first, images.second),
                mascotFor(links.first, links.second),
            )
        }
    }

    @Test
    fun `should freeze when Mullvad blocks or fails regardless of WireGuard status`() {
        for (mullvad in listOf(Blocked, Blocking, Error)) {
            for (wireGuard in MainConnectionStatus.entries) {
                assertEquals(MascotState(Frozen, Frozen), mascotFor(mullvad, wireGuard))
            }
        }
    }

    @Test
    fun `should freeze for a WireGuard error only when Mullvad is not active`() {
        assertEquals(MascotState(Frozen, Frozen), mascotFor(Disconnected, Error))
        assertEquals(MascotState(Frozen, Frozen), mascotFor(Disconnecting, Error))
        assertEquals(MascotState(Mullvad, Mullvad), mascotFor(Connected, Error))
        assertEquals(MascotState(Idle, Mullvad), mascotFor(Connecting, Error))
    }

    @Test
    fun `should wipe into and out of frozen artwork`() {
        val blocked = mascotFor(Blocked, Disconnected)
        val disconnected = mascotFor(Disconnected, Disconnected)
        val connected = mascotFor(Connected, Disconnected)
        val connecting = mascotFor(Connecting, Disconnected)

        assertEquals(
            MascotTransition(Mullvad, Frozen, MascotWipeMode.Once),
            transitionFor(connected, blocked),
        )
        assertEquals(
            MascotTransition(Frozen, Mullvad, MascotWipeMode.Loop),
            transitionFor(blocked, connecting),
        )
        assertEquals(
            MascotTransition(Frozen, Idle, MascotWipeMode.Once),
            transitionFor(blocked, disconnected),
        )
        assertEquals(
            MascotTransition(Idle, Frozen, MascotWipeMode.Once),
            transitionFor(disconnected, blocked),
        )
    }

    @Test
    fun `should wipe once between any two settled images`() {
        for (from in MascotImage.entries) {
            for (to in MascotImage.entries) {
                assertEquals(
                    MascotTransition(from, to, MascotWipeMode.Once),
                    transitionFor(MascotState(from, from), MascotState(to, to)),
                )
            }
        }
    }

    @Test
    fun `should loop while adding a leg and finish once into the same image`() {
        for ((from, to) in connecting.values) {
            val pending = MascotState(from, to)
            assertEquals(
                MascotTransition(from, to, MascotWipeMode.Loop),
                transitionFor(MascotState(from, from), pending),
            )
            assertEquals(
                MascotTransition(from, to, MascotWipeMode.Once),
                transitionFor(pending, MascotState(to, to)),
            )
        }
    }

    @Test
    fun `should use current established legs on reconnect or a changed pending state`() {
        val pending = MascotState(Mullvad, Both)
        val expected = MascotTransition(Mullvad, Both, MascotWipeMode.Loop)
        assertEquals(expected, transitionFor(MascotState(Both, Both), pending))
        assertEquals(expected, transitionFor(MascotState(Idle, Both), pending))
        assertEquals(expected, transitionFor(pending, pending))
    }

    @Test
    fun `should converge to the actual artwork when connecting is cancelled`() {
        val connected = MascotState(Mullvad, Mullvad)
        assertEquals(
            MascotTransition(Mullvad, Mullvad, MascotWipeMode.Once),
            transitionFor(MascotState(Mullvad, Both), connected),
        )
    }

    @Test
    fun `should show stars only when preview opts in and connects without reduced motion`() {
        val pending = MascotState(Idle, Mullvad)
        val connected = MascotState(Mullvad, Mullvad)
        assertFalse(showMascotStars(pending, previewEnabled = false, reduceMotion = false))
        assertFalse(showMascotStars(pending, previewEnabled = true, reduceMotion = true))
        assertFalse(showMascotStars(connected, previewEnabled = true, reduceMotion = false))
        assertTrue(showMascotStars(pending, previewEnabled = true, reduceMotion = false))
    }

    @Test
    fun `should move the soft reveal edge from below the image to above it`() {
        val start = mascotRevealMask(0f)
        val early = mascotRevealMask(0.25f)
        val late = mascotRevealMask(0.75f)
        val end = mascotRevealMask(1f)
        assertEquals(start, mascotRevealMask(-1f))
        assertEquals(end, mascotRevealMask(2f))
        assertTrue(start.transparentThrough >= 1f)
        assertEquals(0f, end.opaqueFrom, 0.00001f)
        assertTrue(late.opaqueFrom < early.transparentThrough)
        assertTrue(early.opaqueFrom in 0f..1f)
        assertTrue(late.transparentThrough in 0f..1f)
        assertEquals(
            early.opaqueFrom - early.transparentThrough,
            late.opaqueFrom - late.transparentThrough,
            0.00001f,
        )
    }
}
