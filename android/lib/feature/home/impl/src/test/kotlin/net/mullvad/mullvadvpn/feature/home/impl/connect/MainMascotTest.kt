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
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotWipeDirection.BottomToTop
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotWipeDirection.TopToBottom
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
            MascotTransition(Mullvad, Frozen, MascotWipeMode.Once, TopToBottom),
            transitionFor(connected, blocked),
        )
        assertEquals(
            MascotTransition(Frozen, Mullvad, MascotWipeMode.Loop, BottomToTop),
            transitionFor(blocked, connecting),
        )
        assertEquals(
            MascotTransition(Frozen, Idle, MascotWipeMode.Once, BottomToTop),
            transitionFor(blocked, disconnected),
        )
        assertEquals(
            MascotTransition(Idle, Frozen, MascotWipeMode.Once, BottomToTop),
            transitionFor(disconnected, blocked),
        )
    }

    @Test
    fun `should wipe once between any two settled images`() {
        for (from in MascotImage.entries) {
            for (to in MascotImage.entries) {
                val transition = transitionFor(MascotState(from, from), MascotState(to, to))
                assertEquals(from, transition.from)
                assertEquals(to, transition.to)
                assertEquals(MascotWipeMode.Once, transition.mode)
            }
        }
    }

    @Test
    fun `should wipe down when dropping a connection and up otherwise`() {
        val dropping =
            setOf(
                Both to Mullvad,
                Both to WireGuard,
                Both to Idle,
                Both to Frozen,
                Mullvad to Idle,
                Mullvad to Frozen,
                WireGuard to Idle,
                WireGuard to Frozen,
            )
        for (from in MascotImage.entries) {
            for (to in MascotImage.entries) {
                val direction = if ((from to to) in dropping) TopToBottom else BottomToTop
                assertEquals(direction, wipeDirection(from, to), "$from to $to")
                assertEquals(
                    direction,
                    transitionFor(MascotState(from, from), MascotState(to, to)).direction,
                )
            }
        }
    }

    @Test
    fun `should loop while adding a leg and finish once into the same image`() {
        for ((from, to) in connecting.values) {
            val pending = MascotState(from, to)
            assertEquals(
                MascotTransition(from, to, MascotWipeMode.Loop, BottomToTop),
                transitionFor(MascotState(from, from), pending),
            )
            assertEquals(
                MascotTransition(from, to, MascotWipeMode.Once, BottomToTop),
                transitionFor(pending, MascotState(to, to)),
            )
        }
    }

    @Test
    fun `should use current established legs on reconnect or a changed pending state`() {
        val pending = MascotState(Mullvad, Both)
        val expected = MascotTransition(Mullvad, Both, MascotWipeMode.Loop, BottomToTop)
        assertEquals(expected, transitionFor(MascotState(Both, Both), pending))
        assertEquals(expected, transitionFor(MascotState(Idle, Both), pending))
        assertEquals(expected, transitionFor(pending, pending))
    }

    @Test
    fun `should converge to the actual artwork when connecting is cancelled`() {
        val connected = MascotState(Mullvad, Mullvad)
        assertEquals(
            MascotTransition(Mullvad, Mullvad, MascotWipeMode.Once, BottomToTop),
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
        assertRevealEdge(BottomToTop, 0f, MascotMask(1f, 1.16f))
        assertRevealEdge(BottomToTop, 0.25f, MascotMask(0.71f, 0.87f))
        assertRevealEdge(BottomToTop, 0.5f, MascotMask(0.42f, 0.58f))
        assertRevealEdge(BottomToTop, 0.75f, MascotMask(0.13f, 0.29f))
        assertRevealEdge(BottomToTop, 1f, MascotMask(-0.16f, 0f))
        assertEquals(mascotRevealMask(0f, BottomToTop), mascotRevealMask(-1f, BottomToTop))
        assertEquals(mascotRevealMask(1f, BottomToTop), mascotRevealMask(2f, BottomToTop))
    }

    @Test
    fun `should move the soft reveal edge from above the image to below it`() {
        assertRevealEdge(TopToBottom, 0f, MascotMask(-0.16f, 0f))
        assertRevealEdge(TopToBottom, 0.5f, MascotMask(0.42f, 0.58f))
        assertRevealEdge(TopToBottom, 1f, MascotMask(1f, 1.16f))
        assertEquals(mascotRevealMask(0f, TopToBottom), mascotRevealMask(-1f, TopToBottom))
        assertEquals(mascotRevealMask(1f, TopToBottom), mascotRevealMask(2f, TopToBottom))
    }

    private fun assertRevealEdge(
        direction: MascotWipeDirection,
        progress: Float,
        expected: MascotMask,
    ) {
        val edge = mascotRevealMask(progress, direction)
        assertEquals(expected.start, edge.start, 0.00001f)
        assertEquals(expected.end, edge.end, 0.00001f)
    }
}
