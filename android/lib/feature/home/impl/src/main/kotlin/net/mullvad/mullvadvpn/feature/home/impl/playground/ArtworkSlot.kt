package net.mullvad.mullvadvpn.feature.home.impl.playground

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotImage
import net.mullvad.mullvadvpn.lib.ui.resource.R

internal enum class ArtworkSlot(@StringRes val label: Int, @DrawableRes val drawable: Int) {
    Disconnected(R.string.disconnected, MascotImage.Disconnected.drawable),
    Mullvad(R.string.settings_mullvad_section, MascotImage.Mullvad.drawable),
    WireGuard(R.string.settings_wireguard_section, MascotImage.WireGuard.drawable),
    Both(R.string.main_mullvad_and_wireguard, MascotImage.Both.drawable),
    Frozen(R.string.main_connection_blocked, MascotImage.Frozen.drawable),
    WireGuardError(R.string.playground_wireguard_error, MascotImage.WireGuardError.drawable),
    MullvadWireGuardError(
        R.string.playground_artwork_mullvad_wireguard_error,
        MascotImage.MullvadWireGuardError.drawable,
    ),
    FrozenWireGuard(
        R.string.playground_artwork_blocked_wireguard,
        MascotImage.FrozenWireGuard.drawable,
    ),
    FrozenWireGuardError(
        R.string.playground_artwork_blocked_wireguard_error,
        MascotImage.FrozenWireGuardError.drawable,
    ),
    Star(R.string.playground_artwork_star, R.drawable.main_orbit_star_placeholder),
}
