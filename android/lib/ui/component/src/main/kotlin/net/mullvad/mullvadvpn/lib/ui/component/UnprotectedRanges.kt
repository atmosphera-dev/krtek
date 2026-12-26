package net.mullvad.mullvadvpn.lib.ui.component

import androidx.annotation.StringRes
import net.mullvad.mullvadvpn.lib.model.UnprotectedReason
import net.mullvad.mullvadvpn.lib.ui.resource.R

@StringRes
fun UnprotectedReason.message(): Int =
    when (this) {
        UnprotectedReason.Interrupted -> R.string.ranges_unprotected_interrupted
        UnprotectedReason.OtherVpn -> R.string.ranges_unprotected_other_vpn
        UnprotectedReason.VpnPermissionMissing -> R.string.ranges_unprotected_permission
    }
