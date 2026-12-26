package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.compose.ui.platform.InfiniteAnimationPolicy
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Blocked
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Blocking
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Connected
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Connecting
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Disconnected
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Disconnecting
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Error
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Paused
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Unprotected
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.WaitingForMullvad
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.WaitingForNetwork
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.Both
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.Disconnected as Idle
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.Frozen
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.FrozenWireGuard
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.FrozenWireGuardError
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.Mullvad
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.MullvadWireGuardError
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.WireGuard
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage.WireGuardError
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotWipeBand.BottomHalf
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotWipeBand.FullHeight
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotWipeDirection.BottomToTop
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotWipeDirection.TopToBottom
import net.mullvad.mullvadvpn.lib.ui.resource.R
import org.junit.jupiter.api.Test

class MainMascotTest {
    private val frozen = setOf(Frozen, FrozenWireGuard, FrozenWireGuardError)

    private val connecting =
        mapOf(
            (Connecting to Disconnected) to (Idle to Mullvad),
            (Disconnected to Connecting) to (Idle to WireGuard),
            (Connecting to Connecting) to (Idle to Both),
            (Connected to Connecting) to (Mullvad to Both),
            (Connecting to Connected) to (WireGuard to Both),
            (Connecting to Error) to (WireGuardError to MullvadWireGuardError),
            (Blocked to Connecting) to (Frozen to FrozenWireGuard),
        )

    @Test
    fun `should apply the helmet only to normal built-in artwork`() {
        val helmet = R.drawable.main_mascot_helmet_sky_blue
        for (image in MascotImage.entries) {
            assertEquals(image !in frozen, shouldApplyMascotHelmet(image, helmet), image.name)
            assertFalse(shouldApplyMascotHelmet(image, null), image.name)
        }
    }

    @Test
    fun `should pick established and destination artwork for every state`() {
        val off = listOf(Idle, WireGuard, WireGuardError)
        val connected = listOf(Mullvad, Both, MullvadWireGuardError)
        val blocked = listOf(Frozen, FrozenWireGuard, FrozenWireGuardError)
        val mullvadRows =
            mapOf(
                Disconnected to (off to off),
                Disconnecting to (off to off),
                WaitingForMullvad to (off to off),
                WaitingForNetwork to (off to off),
                Paused to (off to off),
                Unprotected to (off to off),
                Connecting to (off to connected),
                Connected to (connected to connected),
                Blocked to (blocked to blocked),
                Blocking to (blocked to blocked),
                Error to (blocked to blocked),
            )
        val wireGuardColumns =
            mapOf(
                Disconnected to (0 to 0),
                Disconnecting to (0 to 0),
                Blocking to (0 to 0),
                Blocked to (0 to 0),
                Connecting to (0 to 1),
                Connected to (1 to 1),
                Error to (2 to 2),
                WaitingForMullvad to (2 to 2),
                WaitingForNetwork to (0 to 0),
                Paused to (0 to 0),
                Unprotected to (0 to 0),
            )
        for (mullvad in MainConnectionStatus.entries) {
            val (established, destination) = mullvadRows.getValue(mullvad)
            for (wireGuard in MainConnectionStatus.entries) {
                val (from, to) = wireGuardColumns.getValue(wireGuard)
                assertEquals(
                    MascotState(established[from], destination[to]),
                    mascotFor(mullvad, wireGuard),
                    "$mullvad / $wireGuard",
                )
            }
        }
    }

    @Test
    fun `should have one image per visual pair`() {
        val visualPairs =
            MullvadVisual.entries.flatMap { mullvad ->
                WireGuardVisual.entries.map { wireGuard -> mullvad to wireGuard }
            }
        assertEquals(visualPairs.size, MascotImage.entries.size)
        assertEquals(
            visualPairs.toSet(),
            MascotImage.entries.map { it.mullvad to it.wireGuard }.toSet(),
        )
        assertEquals(frozen, MascotImage.entries.filter { it.isFrozen }.toSet())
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
    fun `should wipe the full height only across the frozen boundary`() {
        for (from in MascotImage.entries) {
            for (to in MascotImage.entries) {
                val band = if ((from in frozen) == (to in frozen)) BottomHalf else FullHeight
                assertWipeBand(from, to, band)
            }
        }
        assertEquals(0.5f, BottomHalf.startY)
        assertEquals(1f, BottomHalf.endY)
        assertEquals(0f, FullHeight.startY)
        assertEquals(1f, FullHeight.endY)
    }

    @Test
    fun `should wipe down when dropping a connection or wilting flowers`() {
        val wilt = setOf(WireGuardError, FrozenWireGuardError)
        val loseOne = wilt + setOf(Idle, Frozen, MullvadWireGuardError)
        val clearError = wilt + setOf(Idle, Frozen)
        val downwardTargets =
            mapOf(
                Idle to wilt,
                WireGuard to loseOne,
                WireGuardError to clearError,
                Mullvad to loseOne,
                Both to (MascotImage.entries.toSet() - Both),
                MullvadWireGuardError to (loseOne + Mullvad),
                Frozen to wilt,
                FrozenWireGuard to loseOne,
                FrozenWireGuardError to clearError,
            )
        for (from in MascotImage.entries) {
            for (to in MascotImage.entries) {
                val direction =
                    if (to in downwardTargets.getValue(from)) TopToBottom else BottomToTop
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
    fun `should round the remaining wipe duration at normal speed`() {
        assertEquals(1600, remainingMascotWipeMillis(0f))
        assertEquals(800, remainingMascotWipeMillis(0.5f))
        assertEquals(320, remainingMascotWipeMillis(0.8001f))
        assertEquals(0, remainingMascotWipeMillis(1f))
    }

    @Test
    fun `should run an infinite animation unless a policy decides otherwise`() = runTest {
        var runs = 0
        runInfiniteAnimation { runs++ }
        assertEquals(1, runs)

        val skipInfinite =
            object : InfiniteAnimationPolicy {
                override suspend fun <R> onInfiniteOperation(block: suspend () -> R): R =
                    throw CancellationException("No infinite animations")
            }
        val animation = launch(skipInfinite) { runInfiniteAnimation { runs++ } }
        animation.join()
        assertTrue(animation.isCancelled)
        assertEquals(1, runs)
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
