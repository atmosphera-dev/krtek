package net.mullvad.mullvadvpn.feature.home.impl.connect

import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Connected
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Connecting
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Disconnected
import org.junit.jupiter.api.Test

class MainMascotTest {
    @Test
    fun `should reveal only when connecting without an established leg`() {
        assertEquals(
            MascotTarget(MascotPresentation.Sketch, MainMascotColouring.Sketch, false),
            mascotTarget(Disconnected, Disconnected),
        )
        val reveal = MascotTarget(MascotPresentation.Wipe, MainMascotColouring.Sketch, false)
        assertEquals(reveal, mascotTarget(Connecting, Disconnected))
        assertEquals(reveal, mascotTarget(Disconnected, Connecting))
        assertEquals(reveal, mascotTarget(Connecting, Connecting))
        assertEquals(
            MascotTarget(MascotPresentation.Colour, MainMascotColouring.Mullvad, false),
            mascotTarget(Connected, Connecting),
        )
        assertEquals(
            MascotTarget(MascotPresentation.Colour, MainMascotColouring.WireGuard, false),
            mascotTarget(Connecting, Connected),
        )
        assertEquals(
            MascotTarget(MascotPresentation.Colour, MainMascotColouring.Both, false),
            mascotTarget(Connected, Connected),
        )
    }

    @Test
    fun `should keep the placeholder stars disabled unless explicitly enabled while connecting`() {
        assertFalse(mascotTarget(Connecting, Disconnected).showStars)
        assertTrue(mascotTarget(Connecting, Disconnected, true).showStars)
        assertFalse(mascotTarget(Disconnected, Connected, true).showStars)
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
