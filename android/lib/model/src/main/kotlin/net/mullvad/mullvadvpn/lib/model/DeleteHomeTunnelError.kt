package net.mullvad.mullvadvpn.lib.model

sealed interface DeleteHomeTunnelError {
    data object Conflict : DeleteHomeTunnelError

    data object InUseBySplitDns : DeleteHomeTunnelError

    data object Unknown : DeleteHomeTunnelError
}
