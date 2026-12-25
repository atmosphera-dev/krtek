package net.mullvad.mullvadvpn.lib.ui.theme.color

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MenuDefaults
import androidx.compose.material3.MenuItemColors
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

const val AlphaVisible = 1f
const val Alpha5 = 0.05f
const val Alpha10 = 0.1f
const val AlphaDisabled = 0.2f
const val Alpha20 = 0.2f
const val AlphaInactive = 0.4f
const val Alpha40 = 0.4f
const val Alpha60 = 0.6f
const val AlphaDisconnectButton = 0.6f
const val AlphaScrollbar = 0.6f
const val AlphaInvisible = 0f
const val Alpha80 = 0.8f

// Special colors
// Positive, success, and selection color for the current app theme.
val ColorScheme.positive: Color
    @Composable get() = LocalAppAccent.current

// WireGuard paused by auto-switch, which is a good state. The same green in every app theme.
val ColorScheme.paused: Color
    @Composable get() = AppAccent.GrassGreen.color

// Static defined warning color
val ColorScheme.warning: Color
    @Composable get() = error

// Disabled colors for buttons
val ColorScheme.tertiaryDisabled: Color
    @Composable get() = PaletteTokens.RaisedPanel

val ColorScheme.primaryDisabled: Color
    @Composable get() = PaletteTokens.Panel

val ColorScheme.errorDisabled: Color
    @Composable get() = PaletteTokens.RaisedPanel

val ColorScheme.highlight: Color
    @Composable get() = PaletteTokens.Black.copy(alpha = Alpha40)

val menuItemColors: MenuItemColors
    @Composable
    get() =
        MenuDefaults.itemColors()
            .copy(
                leadingIconColor = MaterialTheme.colorScheme.onSurface,
                textColor = MaterialTheme.colorScheme.onSurface,
            )
