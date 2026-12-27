package net.mullvad.mullvadvpn.lib.pushnotification.ranges

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.annotation.StringRes
import androidx.core.app.NotificationCompat
import net.mullvad.mullvadvpn.lib.common.util.getSupportedPendingIntentFlags
import net.mullvad.mullvadvpn.lib.common.util.openAppIntent
import net.mullvad.mullvadvpn.lib.model.Notification
import net.mullvad.mullvadvpn.lib.model.UnprotectedReason
import net.mullvad.mullvadvpn.lib.ui.resource.R

// No name of the app or of a range: a disguised app shows this too.
internal fun Notification.RangesUnprotected.toNotification(context: Context) =
    NotificationCompat.Builder(context, channelId.value)
        .setContentIntent(contentIntent(context))
        .setContentTitle(context.getString(R.string.ranges_unprotected_title))
        .setContentText(context.getString(reason.shortText()))
        .setSmallIcon(R.drawable.small_logo_white)
        .setOngoing(ongoing)
        .setOnlyAlertOnce(true)
        .setVisibility(NotificationCompat.VISIBILITY_SECRET)
        .build()

private fun contentIntent(context: Context): PendingIntent {
    val intent =
        openAppIntent(context.packageName).apply {
            flags = Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP
        }
    return PendingIntent.getActivity(context, 1, intent, getSupportedPendingIntentFlags())
}

@StringRes
internal fun UnprotectedReason.shortText(): Int =
    when (this) {
        UnprotectedReason.Interrupted -> R.string.ranges_unprotected_interrupted_short
        UnprotectedReason.OtherVpn -> R.string.ranges_unprotected_other_vpn_short
        UnprotectedReason.VpnPermissionMissing -> R.string.ranges_unprotected_permission_short
    }
