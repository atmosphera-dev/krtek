package net.mullvad.mullvadvpn.feature.home.impl.playground

import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotArtwork
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage
import net.mullvad.mullvadvpn.feature.home.impl.connect.scaledMillis
import net.mullvad.mullvadvpn.lib.ui.resource.R
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Test

class PlaygroundArtworkTest {
    @Test
    fun `frozen artwork should have its own slot between both and star`() {
        val frozen = ArtworkSlot.Frozen
        assertEquals(ArtworkSlot.Both.ordinal + 1, frozen.ordinal)
        assertEquals(frozen.ordinal + 1, ArtworkSlot.WireGuardError.ordinal)
        assertEquals(R.string.main_connection_blocked, frozen.label)
        assertEquals(MascotImage.Frozen.drawable, frozen.drawable)
    }

    @Test
    fun `artwork slots should cover every mascot image plus the star`() {
        val mascotSlots = ArtworkSlot.entries.filterNot { it == ArtworkSlot.Star }
        assertEquals(MascotImage.entries.size, mascotSlots.size)
        assertEquals(
            MascotImage.entries.map { it.drawable }.toSet(),
            mascotSlots.map { it.drawable }.toSet(),
        )
        assertEquals(R.string.playground_wireguard_error, ArtworkSlot.WireGuardError.label)
        assertEquals(ArtworkSlot.entries.last(), ArtworkSlot.Star)
    }

    @Test
    fun `combined artwork should have distinct labels and matching drawables`() {
        assertEquals(
            mapOf(
                R.string.playground_artwork_mullvad_wireguard_error to
                    MascotImage.MullvadWireGuardError.drawable,
                R.string.playground_artwork_blocked_wireguard to
                    MascotImage.FrozenWireGuard.drawable,
                R.string.playground_artwork_blocked_wireguard_error to
                    MascotImage.FrozenWireGuardError.drawable,
            ),
            listOf(
                    ArtworkSlot.MullvadWireGuardError,
                    ArtworkSlot.FrozenWireGuard,
                    ArtworkSlot.FrozenWireGuardError,
                )
                .associate { it.label to it.drawable },
        )
    }

    @Test
    fun `each slot should resolve independently and reset to the resource fallback`() {
        val defaults = MascotArtwork<String>()
        val overrides =
            ArtworkSlot.entries.fold(defaults) { images, slot ->
                images.replace(slot.drawable, slot.name)
            }
        for (slot in ArtworkSlot.entries) {
            assertNull(defaults.resolve(slot.drawable))
            assertEquals(slot.name, overrides.resolve(slot.drawable))
            val reset = overrides.reset(slot.drawable)
            assertNull(reset.resolve(slot.drawable))
            for (other in ArtworkSlot.entries.filterNot { it == slot }) {
                assertEquals(other.name, reset.resolve(other.drawable))
            }
        }
    }

    @Test
    fun `speed should scale both animation periods and round the remaining wipe`() {
        assertEquals(1600, scaledMillis(1600f, 1f))
        assertEquals(800, scaledMillis(1600f, 2f))
        assertEquals(9600, scaledMillis(2400f, 0.25f))
        assertEquals(320, scaledMillis(479.5f, 1.5f))
        assertEquals(0, scaledMillis(0f, 2f))
    }

    @Test
    fun `decoded artwork should preserve aspect ratio without retaining full resolution`() {
        assertEquals(504 to 324, artworkSize(504, 324))
        assertEquals(2048 to 1024, artworkSize(8192, 4096))
        assertEquals(1 to 2048, artworkSize(1, 4096))
    }
}
