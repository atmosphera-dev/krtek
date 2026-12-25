package net.mullvad.mullvadvpn.lib.common.compose

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.location.LocationManager
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import net.mullvad.mullvadvpn.lib.common.util.locationAccess
import net.mullvad.mullvadvpn.lib.model.LocationAccess

/**
 * The current location access. Permission dialogs and Android settings both pause the screen, so
 * grants are read again on resume. The Location switch can change while the screen stays resumed.
 */
@Composable
fun rememberLocationAccess(): State<LocationAccess> {
    val context = LocalContext.current
    val access = remember(context) { mutableStateOf(context.locationAccess()) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { access.value = context.locationAccess() }
    DisposableEffect(context) {
        val receiver =
            object : BroadcastReceiver() {
                override fun onReceive(receiverContext: Context, intent: Intent) {
                    access.value = context.locationAccess()
                }
            }
        ContextCompat.registerReceiver(
            context,
            receiver,
            IntentFilter(LocationManager.MODE_CHANGED_ACTION),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        onDispose { context.unregisterReceiver(receiver) }
    }
    return access
}
