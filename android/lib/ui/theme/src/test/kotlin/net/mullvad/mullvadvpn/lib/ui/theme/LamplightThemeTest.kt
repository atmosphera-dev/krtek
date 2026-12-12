package net.mullvad.mullvadvpn.lib.ui.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import net.mullvad.mullvadvpn.lib.ui.theme.color.ColorDarkTokens
import net.mullvad.mullvadvpn.lib.ui.theme.color.PaletteTokens
import net.mullvad.mullvadvpn.lib.ui.theme.dimensions.defaultDimensions
import net.mullvad.mullvadvpn.lib.ui.theme.shape.GroupCornerRadius
import net.mullvad.mullvadvpn.lib.ui.theme.typeface.Atkinson
import net.mullvad.mullvadvpn.lib.ui.theme.typeface.Fraunces
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test

class LamplightThemeTest {
    @Test
    fun `should use the Lamplight palette in the dark theme`() {
        assertEquals(Color(0xFF000000), ColorDarkTokens.Background)
        assertEquals(Color(0xFF14120F), ColorDarkTokens.SurfaceContainerHighest)
        assertEquals(Color(0xFF221F1B), ColorDarkTokens.OutlineVariant)
        assertEquals(Color(0xFFF2A79A), ColorDarkTokens.Error)
        assertEquals(Color(0xFFF5EFE6), ColorDarkTokens.OnSurface)
        assertEquals(Color(0xFFA59B8F), ColorDarkTokens.OnSurfaceVariant)
        assertEquals(Color(0xFFF3C12E), PaletteTokens.HatYellow)
    }

    @Test
    fun `should use Fraunces for headings and Atkinson for rows and values`() {
        assertEquals(Fraunces, LamplightTypography.titleLarge.fontFamily)
        assertEquals(Fraunces, LamplightTypography.titleSmall.fontFamily)
        assertEquals(FontWeight.SemiBold, LamplightTypography.titleLarge.fontWeight)
        assertEquals(Atkinson, LamplightTypography.titleMedium.fontFamily)
        assertEquals(FontWeight.SemiBold, LamplightTypography.titleMedium.fontWeight)
        assertEquals(Atkinson, LamplightTypography.bodyMedium.fontFamily)
        assertEquals(FontWeight.Normal, LamplightTypography.bodyMedium.fontWeight)
    }

    @Test
    fun `should use the shared spacing scale for groups`() {
        assertEquals(16.dp, GroupCornerRadius)
        assertEquals(1.dp, defaultDimensions.listItemDivider)
        assertEquals(8.dp, defaultDimensions.groupTextSpacing)
        assertEquals(16.dp, defaultDimensions.groupSpacing)
        assertEquals(24.dp, defaultDimensions.sectionSpacing)
    }
}
