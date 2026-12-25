package net.mullvad.mullvadvpn.lib.common.util

import android.app.PendingIntent
import android.app.PendingIntent.FLAG_IMMUTABLE
import android.content.Intent
import android.os.Build

fun getSupportedPendingIntentFlags(): Int {
    return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
        PendingIntent.FLAG_UPDATE_CURRENT or FLAG_IMMUTABLE
    } else {
        PendingIntent.FLAG_UPDATE_CURRENT or FLAG_IMMUTABLE
    }
}

/**
 * Opens the app the way its launcher icon does, delivering [action]. The selector picks whichever
 * launcher alias is enabled when the intent is sent, so the start always shows the identity the
 * user chose, also when a notification was posted before the identity changed.
 */
fun openAppIntent(packageName: String, action: String = Intent.ACTION_MAIN): Intent =
    Intent(action).apply {
        selector =
            Intent(Intent.ACTION_MAIN).apply {
                addCategory(Intent.CATEGORY_LAUNCHER)
                setPackage(packageName)
            }
    }
