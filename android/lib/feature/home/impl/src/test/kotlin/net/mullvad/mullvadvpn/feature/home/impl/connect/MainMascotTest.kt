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
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.WaitingForMullvad
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.Both
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.Disconnected as Idle
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.Frozen
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.Mullvad
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.WireGuard
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.WireGuardError
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotWipeBand.BottomHalf
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotWipeBand.FullHeight
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotWipeDirection.BottomToTop
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotWipeDirection.TopToBottom
import net.mullvad.mullvadvpn.lib.ui.resource.R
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
    fun `should apply the helmet only to normal built-in artwork`() {
        val helmet = R.drawable.main_mascot_helmet_sky_blue
        for (image in listOf(Idle, Mullvad, WireGuard, Both, WireGuardError)) {
            assertTrue(
                shouldApplyMascotHelmet(image, helmet, hasCustomOverride = false),
                image.name,
            )
        }
        assertFalse(shouldApplyMascotHelmet(Frozen, helmet, hasCustomOverride = false))
        for (image in MascotImage.entries) {
            assertFalse(
                shouldApplyMascotHelmet(image, helmet, hasCustomOverride = true),
                image.name,
            )
            assertFalse(shouldApplyMascotHelmet(image, null, hasCustomOverride = false), image.name)
            assertFalse(shouldApplyMascotHelmet(image, null, hasCustomOverride = true), image.name)
        }
    }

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
    fun `should show dead flowers for a WireGuard error or wait with Mullvad off`() {
        for (wireGuard in listOf(Error, WaitingForMullvad)) {
            assertEquals(
                MascotState(WireGuardError, WireGuardError),
                mascotFor(Disconnected, wireGuard),
            )
            assertEquals(
                MascotState(WireGuardError, WireGuardError),
                mascotFor(Disconnecting, wireGuard),
            )
            assertEquals(MascotState(Mullvad, Mullvad), mascotFor(Connected, wireGuard))
            assertEquals(MascotState(Idle, Mullvad), mascotFor(Connecting, wireGuard))
        }
    }

    @Test
    fun `should wipe dead flowers in and out from above within the bottom half`() {
        val disconnected = mascotFor(Disconnected, Disconnected)
        val waiting = mascotFor(Disconnected, WaitingForMullvad)
        assertEquals(
            MascotTransition(Idle, WireGuardError, MascotWipeMode.Once, TopToBottom, BottomHalf),
            transitionFor(disconnected, waiting),
        )
        assertEquals(
            MascotTransition(WireGuardError, Idle, MascotWipeMode.Once, TopToBottom, BottomHalf),
            transitionFor(waiting, disconnected),
        )
    }

    @Test
    fun `should wipe into and out of frozen artwork`() {
        val blocked = mascotFor(Blocked, Disconnected)
        val disconnected = mascotFor(Disconnected, Disconnected)
        val connected = mascotFor(Connected, Disconnected)
        val connecting = mascotFor(Connecting, Disconnected)

        assertEquals(
            MascotTransition(Mullvad, Frozen, MascotWipeMode.Once, TopToBottom, FullHeight),
            transitionFor(connected, blocked),
        )
        assertEquals(
            MascotTransition(Frozen, Mullvad, MascotWipeMode.Loop, BottomToTop, FullHeight),
            transitionFor(blocked, connecting),
        )
        assertEquals(
            MascotTransition(Frozen, Idle, MascotWipeMode.Once, BottomToTop, FullHeight),
            transitionFor(blocked, disconnected),
        )
        assertEquals(
            MascotTransition(Idle, Frozen, MascotWipeMode.Once, BottomToTop, FullHeight),
            transitionFor(disconnected, blocked),
        )
    }

    @Test
    fun `should retain full height progress when a Frozen exit settles at the same destination`() {
        val frozen = mascotFor(Blocked, Disconnected)
        val connecting = mascotFor(Connecting, Disconnected)
        val settled = mascotFor(Connected, Disconnected)
        val initial = transitionFor(frozen, connecting)
        val active = MascotPassSpec(initial.from, initial.to, initial.direction, initial.band)
        val next = transitionFor(connecting, settled)

        assertEquals(FullHeight, active.band)
        assertEquals(BottomHalf, next.band)
        assertTrue(shouldKeepActivePass(active, next, sameState = false))
    }

    @Test
    fun `should restart a Frozen exit when the destination or direction changes`() {
        val frozen = mascotFor(Blocked, Disconnected)
        val connecting = mascotFor(Connecting, Disconnected)
        val initial = transitionFor(frozen, connecting)
        val active = MascotPassSpec(initial.from, initial.to, initial.direction, initial.band)
        val retarget = transitionFor(connecting, mascotFor(Connecting, Connecting))
        val settle = transitionFor(connecting, mascotFor(Connected, Disconnected))

        assertEquals(Both, retarget.to)
        assertFalse(shouldKeepActivePass(active, retarget, sameState = false))
        assertFalse(
            shouldKeepActivePass(active, settle.copy(direction = TopToBottom), sameState = false)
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
    fun `should limit normal wipes to the bottom half and keep frozen wipes full height`() {
        val normal = listOf(Idle, Mullvad, WireGuard, Both, WireGuardError)
        for (from in normal) {
            for (to in normal) {
                assertWipeBand(from, to, BottomHalf)
            }
            assertWipeBand(from, Frozen, FullHeight)
            assertWipeBand(Frozen, from, FullHeight)
        }
        assertWipeBand(Frozen, Frozen, FullHeight)
        assertEquals(0.5f, BottomHalf.startY)
        assertEquals(1f, BottomHalf.endY)
        assertEquals(0f, FullHeight.startY)
        assertEquals(1f, FullHeight.endY)
    }

    @Test
    fun `should wipe down when dropping a connection or wilting flowers`() {
        val dropping =
            setOf(
                Both to Mullvad,
                Both to WireGuard,
                Both to WireGuardError,
                Both to Idle,
                Both to Frozen,
                Mullvad to Idle,
                Mullvad to Frozen,
                Mullvad to WireGuardError,
                WireGuard to Idle,
                WireGuard to Frozen,
                WireGuard to WireGuardError,
                Idle to WireGuardError,
                Frozen to WireGuardError,
                WireGuardError to Idle,
                WireGuardError to WireGuardError,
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
                MascotTransition(from, to, MascotWipeMode.Loop, BottomToTop, BottomHalf),
                transitionFor(MascotState(from, from), pending),
            )
            assertEquals(
                MascotTransition(from, to, MascotWipeMode.Once, BottomToTop, BottomHalf),
                transitionFor(pending, MascotState(to, to)),
            )
        }
    }

    @Test
    fun `should use current established legs on reconnect or a changed pending state`() {
        val pending = MascotState(Mullvad, Both)
        val expected = MascotTransition(Mullvad, Both, MascotWipeMode.Loop, BottomToTop, BottomHalf)
        assertEquals(expected, transitionFor(MascotState(Both, Both), pending))
        assertEquals(expected, transitionFor(MascotState(Idle, Both), pending))
        assertEquals(expected, transitionFor(pending, pending))
    }

    @Test
    fun `should converge to the actual artwork when connecting is cancelled`() {
        val connected = MascotState(Mullvad, Mullvad)
        assertEquals(
            MascotTransition(Mullvad, Mullvad, MascotWipeMode.Once, BottomToTop, BottomHalf),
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
        assertEquals(
            mascotRevealMask(0f, BottomToTop, FullHeight),
            mascotRevealMask(-1f, BottomToTop, FullHeight),
        )
        assertEquals(
            mascotRevealMask(1f, BottomToTop, FullHeight),
            mascotRevealMask(2f, BottomToTop, FullHeight),
        )
    }

    @Test
    fun `should move the soft reveal edge from above the image to below it`() {
        assertRevealEdge(TopToBottom, 0f, MascotMask(-0.16f, 0f))
        assertRevealEdge(TopToBottom, 0.5f, MascotMask(0.42f, 0.58f))
        assertRevealEdge(TopToBottom, 1f, MascotMask(1f, 1.16f))
        assertEquals(
            mascotRevealMask(0f, TopToBottom, FullHeight),
            mascotRevealMask(-1f, TopToBottom, FullHeight),
        )
        assertEquals(
            mascotRevealMask(1f, TopToBottom, FullHeight),
            mascotRevealMask(2f, TopToBottom, FullHeight),
        )
    }

    @Test
    fun `should reveal the bottom-half band from bottom to top`() {
        assertRevealEdge(BottomToTop, 0f, MascotMask(1f, 1.08f), BottomHalf)
        assertRevealEdge(BottomToTop, 0.5f, MascotMask(0.71f, 0.79f), BottomHalf)
        assertRevealEdge(BottomToTop, 1f, MascotMask(0.42f, 0.5f), BottomHalf)
    }

    @Test
    fun `should reveal the bottom-half band from top to bottom`() {
        assertRevealEdge(TopToBottom, 0f, MascotMask(0.42f, 0.5f), BottomHalf)
        assertRevealEdge(TopToBottom, 0.5f, MascotMask(0.71f, 0.79f), BottomHalf)
        assertRevealEdge(TopToBottom, 1f, MascotMask(1f, 1.08f), BottomHalf)
    }

    private fun assertWipeBand(from: MascotImage, to: MascotImage, expected: MascotWipeBand) {
        val transition = transitionFor(MascotState(from, from), MascotState(to, to))
        assertEquals(expected, wipeBand(from, to), "$from to $to")
        assertEquals(expected, transition.band, "$from to $to")
    }

    private fun assertRevealEdge(
        direction: MascotWipeDirection,
        progress: Float,
        expected: MascotMask,
        band: MascotWipeBand = FullHeight,
    ) {
        val edge = mascotRevealMask(progress, direction, band)
        assertEquals(expected.start, edge.start, 0.00001f)
        assertEquals(expected.end, edge.end, 0.00001f)
    }
}
