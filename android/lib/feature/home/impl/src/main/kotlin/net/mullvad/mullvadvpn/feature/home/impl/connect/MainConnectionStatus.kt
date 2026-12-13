package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import net.mullvad.mullvadvpn.lib.model.ActionAfterDisconnect
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.TunnelState
import net.mullvad.mullvadvpn.lib.ui.resource.R

internal enum class MullvadToggleAction(@StringRes val label: Int) {
    Connect(R.string.connect),
    Disconnect(R.string.disconnect),
    Cancel(R.string.cancel),
    Dismiss(R.string.dismiss),
}

internal data class MullvadToggle(val checked: Boolean, val action: MullvadToggleAction?)

internal fun mullvadToggle(status: MainConnectionStatus): MullvadToggle =
    when (status) {
        MainConnectionStatus.Connected -> MullvadToggle(true, MullvadToggleAction.Disconnect)
        MainConnectionStatus.Connecting -> MullvadToggle(true, MullvadToggleAction.Cancel)
        MainConnectionStatus.Blocked -> MullvadToggle(true, MullvadToggleAction.Disconnect)
        MainConnectionStatus.Error -> MullvadToggle(true, MullvadToggleAction.Dismiss)
        MainConnectionStatus.Disconnecting,
        MainConnectionStatus.Blocking -> MullvadToggle(true, MullvadToggleAction.Disconnect)
        MainConnectionStatus.Disconnected -> MullvadToggle(false, MullvadToggleAction.Connect)
    }

internal enum class MainConnectionStatus(@StringRes val label: Int) {
    Connected(R.string.connected),
    Connecting(R.string.connecting),
    Disconnected(R.string.disconnected),
    Disconnecting(R.string.disconnecting),
    Blocking(R.string.blocking),
    Blocked(R.string.main_connection_blocked),
    Error(R.string.error_state),
}

internal enum class MainMascotColouring(@DrawableRes val drawable: Int) {
    Sketch(R.drawable.main_mascot_sketch),
    Mullvad(R.drawable.main_mascot_mullvad_placeholder),
    WireGuard(R.drawable.main_mascot_wireguard_placeholder),
    Both(R.drawable.main_mascot_both_placeholder),
}

internal fun mullvadStatus(state: TunnelState): MainConnectionStatus =
    when (state) {
        is TunnelState.Connected -> MainConnectionStatus.Connected
        is TunnelState.Connecting -> MainConnectionStatus.Connecting
        is TunnelState.Disconnected -> MainConnectionStatus.Disconnected
        is TunnelState.Disconnecting ->
            when (state.actionAfterDisconnect) {
                ActionAfterDisconnect.Nothing -> MainConnectionStatus.Disconnecting
                ActionAfterDisconnect.Block -> MainConnectionStatus.Blocking
                ActionAfterDisconnect.Reconnect -> MainConnectionStatus.Connecting
            }
        is TunnelState.Error ->
            if (state.errorState.isBlocking) MainConnectionStatus.Blocked
            else MainConnectionStatus.Error
    }

internal fun wireGuardStatus(enabled: Boolean, state: HomeTunnelState?): MainConnectionStatus =
    if (!enabled) MainConnectionStatus.Disconnected
    else
        when (state) {
            is HomeTunnelState.Connected -> MainConnectionStatus.Connected
            HomeTunnelState.Connecting -> MainConnectionStatus.Connecting
            HomeTunnelState.CarrierFailed,
            HomeTunnelState.CredentialsUnavailable -> MainConnectionStatus.Error
            HomeTunnelState.Inactive,
            null -> MainConnectionStatus.Disconnected
        }

@StringRes
internal fun statusText(mullvad: MainConnectionStatus, wireGuard: MainConnectionStatus): Int =
    when {
        mullvad == MainConnectionStatus.Blocked -> mullvad.label
        MainConnectionStatus.Connecting in listOf(mullvad, wireGuard) -> R.string.connecting
        MainConnectionStatus.Connected in listOf(mullvad, wireGuard) -> R.string.connected
        else -> mullvad.label
    }

@StringRes
internal fun connectionNames(mullvad: MainConnectionStatus, wireGuard: MainConnectionStatus): Int? {
    val namedStatus =
        when {
            mullvad == MainConnectionStatus.Blocked -> MainConnectionStatus.Blocked
            MainConnectionStatus.Connecting in listOf(mullvad, wireGuard) ->
                MainConnectionStatus.Connecting
            else -> MainConnectionStatus.Connected
        }
    return when {
        mullvad == namedStatus && wireGuard == namedStatus -> R.string.main_mullvad_and_wireguard
        mullvad == namedStatus -> R.string.settings_mullvad_section
        wireGuard == namedStatus -> R.string.settings_wireguard_section
        else -> null
    }
}

internal fun mascotColouring(
    mullvad: MainConnectionStatus,
    wireGuard: MainConnectionStatus,
): MainMascotColouring =
    when {
        mullvad == MainConnectionStatus.Connected && wireGuard == MainConnectionStatus.Connected ->
            MainMascotColouring.Both
        mullvad == MainConnectionStatus.Connected -> MainMascotColouring.Mullvad
        wireGuard == MainConnectionStatus.Connected -> MainMascotColouring.WireGuard
        else -> MainMascotColouring.Sketch
    }

@StringRes
internal fun wireGuardTrafficNote(
    mullvad: MainConnectionStatus,
    wireGuard: MainConnectionStatus,
    lockdown: Boolean?,
): Int? =
    if (
        mullvad == MainConnectionStatus.Disconnected && wireGuard == MainConnectionStatus.Connected
    ) {
        when (lockdown) {
            true -> R.string.main_wireguard_lockdown
            false -> R.string.main_wireguard_direct
            null -> null
        }
    } else {
        null
    }

internal fun LocalNetworkAccess.withWireGuardEnabled(enabled: Boolean): LocalNetworkAccess? {
    val profile = homeTunnels.singleOrNull()
    return if (profile == null || profile.enabled == enabled || validationError() != null) null
    else
        copy(homeTunnels = listOf(profile.copy(enabled = enabled))).takeIf {
            it.validationError() == null
        }
}
