package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.annotation.DrawableRes
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Blocked
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Blocking
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Connected
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Connecting
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Error
import net.mullvad.mullvadvpn.lib.ui.resource.R

internal enum class MascotImage(@DrawableRes val drawable: Int) {
    Disconnected(R.drawable.main_mascot_disconnected),
    Mullvad(R.drawable.main_mascot_mullvad),
    WireGuard(R.drawable.main_mascot_wireguard),
    Both(R.drawable.main_mascot_both),
    Frozen(R.drawable.main_mascot_frozen),
}

internal data class MascotState(val established: MascotImage, val destination: MascotImage) {
    val connecting: Boolean
        get() = established != destination
}

internal enum class MascotWipeMode {
    Once,
    Loop,
}

internal data class MascotTransition(
    val from: MascotImage,
    val to: MascotImage,
    val mode: MascotWipeMode,
)

internal fun mascotFor(
    mullvad: MainConnectionStatus,
    wireGuard: MainConnectionStatus,
): MascotState {
    val frozen =
        when (mullvad) {
            Blocked,
            Blocking,
            Error -> true
            Connected,
            Connecting -> false
            else -> wireGuard == Error
        }
    if (frozen) {
        return MascotState(MascotImage.Frozen, MascotImage.Frozen)
    }
    return MascotState(
        established = mascotImage(mullvad == Connected, wireGuard == Connected),
        destination =
            mascotImage(
                mullvad == Connected || mullvad == Connecting,
                wireGuard == Connected || wireGuard == Connecting,
            ),
    )
}

internal fun transitionFor(previous: MascotState, next: MascotState): MascotTransition {
    val from =
        if (next.connecting && (previous.connecting || previous.established == next.destination)) {
            // A changed connecting target (or a reconnect) starts with the established legs.
            next.established
        } else {
            previous.established
        }
    return MascotTransition(
        from = from,
        to = next.destination,
        mode = if (next.connecting) MascotWipeMode.Loop else MascotWipeMode.Once,
    )
}

internal fun showMascotStars(
    state: MascotState,
    previewEnabled: Boolean,
    reduceMotion: Boolean,
): Boolean = state.connecting && previewEnabled && !reduceMotion

private fun mascotImage(mullvad: Boolean, wireGuard: Boolean): MascotImage =
    when {
        mullvad && wireGuard -> MascotImage.Both
        mullvad -> MascotImage.Mullvad
        wireGuard -> MascotImage.WireGuard
        else -> MascotImage.Disconnected
    }
