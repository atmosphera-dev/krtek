package net.mullvad.talpid

import android.net.ConnectivityManager
import android.net.Network
import co.touchlab.kermit.Logger

/**
 * Reports what can make another set-up of the interface succeed, after Android took it away. The
 * daemon decides whether and when to try: nothing here sets anything up.
 */
internal class CaptureSetUpObserver(
    private val connectivity: ConnectivityManager,
    private val changed: () -> Unit,
) {
    private val defaultNetwork =
        object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) = changed()
        }
    private var registered = false

    fun start() {
        try {
            connectivity.registerDefaultNetworkCallback(defaultNetwork)
            registered = true
        } catch (error: RuntimeException) {
            // The daemon also tries again by itself, only later.
            Logger.w("Network changes will not hasten another set-up: $error")
        }
    }

    /** The user opened the app. */
    fun appOpened() = changed()

    fun close() {
        if (!registered) return
        registered = false
        connectivity.unregisterNetworkCallback(defaultNetwork)
    }
}
