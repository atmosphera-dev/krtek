package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.annotation.DrawableRes
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Blocked
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Blocking
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Connected
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Connecting
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Disconnected
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Disconnecting
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Error
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.WaitingForMullvad
import net.mullvad.mullvadvpn.lib.ui.resource.R

internal enum class MascotImage(@DrawableRes val drawable: Int) {
    Disconnected(R.drawable.main_mascot_disconnected),
    Mullvad(R.drawable.main_mascot_mullvad),
    WireGuard(R.drawable.main_mascot_wireguard),
    Both(R.drawable.main_mascot_both),
    Frozen(R.drawable.main_mascot_frozen),
    WireGuardError(R.drawable.main_mascot_wireguard_error),
}

internal data class MascotState(val established: MascotImage, val destination: MascotImage) {
    val connecting: Boolean
        get() = established != destination
}

internal enum class MascotWipeMode {
    Once,
    Loop,
}

internal enum class MascotWipeDirection {
    BottomToTop,
    TopToBottom,
}

internal enum class MascotWipeBand(val startY: Float, val endY: Float) {
    BottomHalf(startY = 0.5f, endY = 1f),
    FullHeight(startY = 0f, endY = 1f),
}

internal data class MascotTransition(
    val from: MascotImage,
    val to: MascotImage,
    val mode: MascotWipeMode,
    val direction: MascotWipeDirection,
    val band: MascotWipeBand,
)

internal fun wipeBand(from: MascotImage, to: MascotImage): MascotWipeBand =
    if (from == MascotImage.Frozen || to == MascotImage.Frozen) MascotWipeBand.FullHeight
    else MascotWipeBand.BottomHalf

internal fun wipeDirection(from: MascotImage, to: MascotImage): MascotWipeDirection =
    when {
        to == MascotImage.WireGuardError -> MascotWipeDirection.TopToBottom
        from == MascotImage.WireGuardError && to == MascotImage.Disconnected ->
            MascotWipeDirection.TopToBottom
        connectionCount(to) < connectionCount(from) -> MascotWipeDirection.TopToBottom
        else -> MascotWipeDirection.BottomToTop
    }

private fun connectionCount(image: MascotImage): Int =
    when (image) {
        MascotImage.Both -> 2
        MascotImage.Mullvad,
        MascotImage.WireGuard -> 1
        MascotImage.Disconnected,
        MascotImage.Frozen,
        MascotImage.WireGuardError -> 0
    }

internal fun mascotFor(
    mullvad: MainConnectionStatus,
    wireGuard: MainConnectionStatus,
): MascotState {
    val errorImage =
        when (mullvad) {
            Blocked,
            Blocking,
            Error -> MascotImage.Frozen
            Disconnected,
            Disconnecting ->
                if (wireGuard == Error || wireGuard == WaitingForMullvad) MascotImage.WireGuardError
                else null
            else -> null
        }
    if (errorImage != null) {
        return MascotState(errorImage, errorImage)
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
        direction = wipeDirection(from, next.destination),
        band = wipeBand(from, next.destination),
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
