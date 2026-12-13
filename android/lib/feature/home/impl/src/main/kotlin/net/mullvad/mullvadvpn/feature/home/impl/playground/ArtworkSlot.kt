package net.mullvad.mullvadvpn.feature.home.impl.playground

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainMascotColouring
import net.mullvad.mullvadvpn.lib.ui.resource.R

internal enum class ArtworkSlot(@StringRes val label: Int, @DrawableRes val drawable: Int) {
    Sketch(R.string.playground_artwork_sketch, MainMascotColouring.Sketch.drawable),
    Mullvad(R.string.settings_mullvad_section, MainMascotColouring.Mullvad.drawable),
    WireGuard(R.string.settings_wireguard_section, MainMascotColouring.WireGuard.drawable),
    Both(R.string.main_mullvad_and_wireguard, MainMascotColouring.Both.drawable),
    Star(R.string.playground_artwork_star, R.drawable.main_orbit_star_placeholder),
}
