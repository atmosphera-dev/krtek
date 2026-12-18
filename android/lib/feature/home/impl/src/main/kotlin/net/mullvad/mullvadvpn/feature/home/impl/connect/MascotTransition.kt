package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.annotation.DrawableRes
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Blocked
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Blocking
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Connected
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Connecting
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.Error
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionStatus.WaitingForMullvad
import net.mullvad.mullvadvpn.lib.ui.resource.R

internal enum class MullvadVisual {
    Off,
    Connected,
    Frozen,
}

internal enum class WireGuardVisual {
    Off,
    Connected,
    Error,
}

internal enum class MascotImage(
    val mullvad: MullvadVisual,
    val wireGuard: WireGuardVisual,
    @DrawableRes val drawable: Int,
) {
    Disconnected(MullvadVisual.Off, WireGuardVisual.Off, R.drawable.main_mascot_disconnected),
    WireGuard(MullvadVisual.Off, WireGuardVisual.Connected, R.drawable.main_mascot_wireguard),
    WireGuardError(
        MullvadVisual.Off,
        WireGuardVisual.Error,
        R.drawable.main_mascot_wireguard_error,
    ),
    Mullvad(MullvadVisual.Connected, WireGuardVisual.Off, R.drawable.main_mascot_mullvad),
    Both(MullvadVisual.Connected, WireGuardVisual.Connected, R.drawable.main_mascot_both),
    MullvadWireGuardError(
        MullvadVisual.Connected,
        WireGuardVisual.Error,
        R.drawable.main_mascot_mullvad_wireguard_error,
    ),
    Frozen(MullvadVisual.Frozen, WireGuardVisual.Off, R.drawable.main_mascot_frozen),
    FrozenWireGuard(
        MullvadVisual.Frozen,
        WireGuardVisual.Connected,
        R.drawable.main_mascot_frozen_wireguard,
    ),
    FrozenWireGuardError(
        MullvadVisual.Frozen,
        WireGuardVisual.Error,
        R.drawable.main_mascot_frozen_wireguard_error,
    );

    val isFrozen: Boolean
        get() = mullvad == MullvadVisual.Frozen
}

private val mascotImages = MascotImage.entries.associateBy { it.mullvad to it.wireGuard }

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
    if (from.isFrozen != to.isFrozen) MascotWipeBand.FullHeight else MascotWipeBand.BottomHalf

internal fun wipeDirection(from: MascotImage, to: MascotImage): MascotWipeDirection {
    val change = connectionCount(to) - connectionCount(from)
    return when {
        change < 0 -> MascotWipeDirection.TopToBottom
        change > 0 -> MascotWipeDirection.BottomToTop
        to.wireGuard == WireGuardVisual.Error -> MascotWipeDirection.TopToBottom
        from.wireGuard == WireGuardVisual.Error && to.wireGuard == WireGuardVisual.Off ->
            MascotWipeDirection.TopToBottom
        else -> MascotWipeDirection.BottomToTop
    }
}

private fun connectionCount(image: MascotImage): Int =
    (if (image.mullvad == MullvadVisual.Connected) 1 else 0) +
        (if (image.wireGuard == WireGuardVisual.Connected) 1 else 0)

private fun mullvadVisual(status: MainConnectionStatus, includeConnecting: Boolean): MullvadVisual =
    when (status) {
        Connected -> MullvadVisual.Connected
        Connecting -> if (includeConnecting) MullvadVisual.Connected else MullvadVisual.Off
        Blocked,
        Blocking,
        Error -> MullvadVisual.Frozen
        else -> MullvadVisual.Off
    }

private fun wireGuardVisual(
    status: MainConnectionStatus,
    includeConnecting: Boolean,
): WireGuardVisual =
    when (status) {
        Connected -> WireGuardVisual.Connected
        Connecting -> if (includeConnecting) WireGuardVisual.Connected else WireGuardVisual.Off
        Error,
        WaitingForMullvad -> WireGuardVisual.Error
        else -> WireGuardVisual.Off
    }

private fun mascotImage(mullvad: MullvadVisual, wireGuard: WireGuardVisual): MascotImage =
    mascotImages.getValue(mullvad to wireGuard)

internal fun mascotFor(
    mullvad: MainConnectionStatus,
    wireGuard: MainConnectionStatus,
): MascotState =
    MascotState(
        established =
            mascotImage(
                mullvadVisual(mullvad, includeConnecting = false),
                wireGuardVisual(wireGuard, includeConnecting = false),
            ),
        destination =
            mascotImage(
                mullvadVisual(mullvad, includeConnecting = true),
                wireGuardVisual(wireGuard, includeConnecting = true),
            ),
    )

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
