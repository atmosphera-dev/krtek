package net.mullvad.mullvadvpn.lib.ui.theme.color

import android.os.Trace
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.AbstractApplier
import androidx.compose.runtime.Composition
import androidx.compose.runtime.Recomposer
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import io.mockk.Runs
import io.mockk.every
import io.mockk.just
import io.mockk.mockkStatic
import kotlin.coroutines.EmptyCoroutineContext
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import net.mullvad.mullvadvpn.lib.ui.theme.LocalAppMascotHelmet
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class AppAccentTest {
    @Test
    fun `each accent should meet AA contrast on panel and black`() {
        AppAccent.entries.forEach { accent ->
            listOf(PaletteTokens.Panel, PaletteTokens.Black).forEach { background ->
                val contrast = contrastRatio(accent.color, background)
                assertTrue(contrast >= 4.5f, "${accent.name} against $background: $contrast")
            }
        }
    }

    @Test
    fun `app theme should expose its accent as the positive color`() {
        withThemeComposition { composition ->
            var positive = Color.Unspecified
            composition.setContent {
                AppTheme(accent = AppAccent.SkyBlue.color) {
                    positive = MaterialTheme.colorScheme.positive
                }
            }
            assertEquals(AppAccent.SkyBlue.color, positive)
        }
    }

    @Test
    fun `pause reason should stay grass green under every accent`() {
        AppAccent.entries.forEach { accent ->
            withThemeComposition { composition ->
                var pauseReason = Color.Unspecified
                composition.setContent {
                    AppTheme(accent = accent.color) {
                        pauseReason = MaterialTheme.colorScheme.pauseReason
                    }
                }
                assertEquals(Color(0xFF6EC244), pauseReason, accent.name)
            }
        }
    }

    @Test
    fun `app theme should expose the selected mascot helmet and default to none`() {
        withThemeComposition { composition ->
            val helmet = 42
            var selectedHelmet: Int? = null
            var defaultHelmet: Int? = helmet
            composition.setContent {
                AppTheme(mascotHelmetRes = helmet) { selectedHelmet = LocalAppMascotHelmet.current }
                AppTheme { defaultHelmet = LocalAppMascotHelmet.current }
            }
            assertEquals(helmet, selectedHelmet)
            assertEquals(null, defaultHelmet)
        }
    }

    private fun withThemeComposition(verify: (Composition) -> Unit) {
        // Compose traces composition through Android's SDK stubs in JVM tests.
        mockkStatic(Trace::class) {
            every { Trace.beginSection(any()) } just Runs
            every { Trace.endSection() } just Runs
            val recomposer = Recomposer(EmptyCoroutineContext)
            val composition = Composition(ThemeApplier(), recomposer)
            try {
                verify(composition)
            } finally {
                composition.dispose()
                recomposer.cancel()
            }
        }
    }

    private fun contrastRatio(first: Color, second: Color): Float {
        val firstLuminance = first.luminance()
        val secondLuminance = second.luminance()
        return (maxOf(firstLuminance, secondLuminance) + 0.05f) /
            (minOf(firstLuminance, secondLuminance) + 0.05f)
    }

    private class ThemeApplier : AbstractApplier<Unit>(Unit) {
        override fun insertTopDown(index: Int, instance: Unit) = Unit

        override fun insertBottomUp(index: Int, instance: Unit) = Unit

        override fun remove(index: Int, count: Int) = Unit

        override fun move(from: Int, to: Int, count: Int) = Unit

        override fun onClear() = Unit
    }
}
