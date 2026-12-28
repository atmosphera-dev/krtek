package net.mullvad.mullvadvpn.feature.home.impl.connect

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
        MainConnectionStatus.Unprotected,
        MainConnectionStatus.Paused,
        MainConnectionStatus.WaitingForNetwork,
        MainConnectionStatus.WaitingForMullvad -> MullvadToggle(false, null)
    }

internal enum class MainConnectionStatus(@StringRes val label: Int) {
    Connected(R.string.connected),
    Connecting(R.string.connecting),
    Disconnected(R.string.disconnected),
    Disconnecting(R.string.disconnecting),
    Blocking(R.string.blocking),
    Blocked(R.string.main_connection_blocked),
    Error(R.string.error_state),
    Unprotected(R.string.ranges_unprotected_status),
    WaitingForMullvad(R.string.home_tunnel_waiting_for_mullvad),
    WaitingForNetwork(R.string.home_tunnel_waiting_for_network),
    Paused(R.string.home_tunnel_paused),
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

internal fun wireGuardStatus(
    enabled: Boolean,
    state: HomeTunnelState?,
    unprotected: Boolean = false,
): MainConnectionStatus =
    if (!enabled) MainConnectionStatus.Disconnected
    else if (unprotected) MainConnectionStatus.Unprotected
    else
        when (state) {
            is HomeTunnelState.Connected -> MainConnectionStatus.Connected
            HomeTunnelState.Connecting -> MainConnectionStatus.Connecting
            HomeTunnelState.WaitingForMullvad -> MainConnectionStatus.WaitingForMullvad
            HomeTunnelState.WaitingForNetwork -> MainConnectionStatus.WaitingForNetwork
            is HomeTunnelState.PausedByCondition -> MainConnectionStatus.Paused
            HomeTunnelState.CarrierFailed,
            HomeTunnelState.CredentialsUnavailable -> MainConnectionStatus.Error
            HomeTunnelState.Inactive,
            null -> MainConnectionStatus.Disconnected
        }

/** [unprotected] also counts while WireGuard is off, but not while Mullvad holds the ranges. */
@StringRes
internal fun statusText(
    mullvad: MainConnectionStatus,
    wireGuard: MainConnectionStatus,
    unprotected: Boolean = false,
): Int =
    when {
        unprotected && mullvad == MainConnectionStatus.Disconnected ->
            MainConnectionStatus.Unprotected.label
        mullvad == MainConnectionStatus.Blocked -> mullvad.label
        MainConnectionStatus.Connecting in listOf(mullvad, wireGuard) -> R.string.connecting
        MainConnectionStatus.Connected in listOf(mullvad, wireGuard) -> R.string.connected
        mullvad == MainConnectionStatus.Disconnected && wireGuard.isNeutralHomeWait() ->
            wireGuard.label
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
        mullvad == MainConnectionStatus.Disconnected && wireGuard.isNeutralHomeWait() ->
            R.string.settings_wireguard_section
        else -> null
    }
}

private fun MainConnectionStatus.isNeutralHomeWait(): Boolean =
    this == MainConnectionStatus.Paused || this == MainConnectionStatus.WaitingForNetwork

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
