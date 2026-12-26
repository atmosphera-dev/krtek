package net.mullvad.talpid

import android.app.AppOpsManager
import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Build
import android.os.Process
import android.os.UserManager
import co.touchlab.kermit.Logger
import java.util.concurrent.ConcurrentHashMap
import net.mullvad.mullvadvpn.lib.common.util.OP_ACTIVATE_VPN
import net.mullvad.mullvadvpn.lib.common.util.hasVpnPermission

/** Result of [CaptureSetUpObserver.block], as the daemon reads it. */
internal object CaptureSetUpBlock {
    const val NONE = 0
    const val OTHER_VPN = 1
    const val NO_PERMISSION = 2
}

/**
 * Knows what stands in the way of setting up the interface, and reports changes that can help. The
 * daemon decides whether and when to try: nothing here sets anything up, and asking changes
 * nothing.
 */
internal class CaptureSetUpObserver(
    private val context: Context,
    private val ownInterfaces: () -> Set<String>,
    private val changed: (explained: Boolean) -> Unit,
) {
    private val connectivity = context.getSystemService(ConnectivityManager::class.java)
    private val appOps = context.getSystemService(AppOpsManager::class.java)
    private val otherVpns = OtherVpnNetworks {
        (context.getSystemService(UserManager::class.java)?.userProfiles?.size ?: 1) > 1
    }
    private val applying = ConcurrentHashMap.newKeySet<Long>()
    private val callbacks = mutableListOf<ConnectivityManager.NetworkCallback>()
    private val permission = AppOpsManager.OnOpChangedListener { _, packageName ->
        if (packageName == null || packageName == context.packageName) {
            changed(context.hasVpnPermission())
        }
    }

    fun start() {
        observe(DefaultNetwork()) { connectivity.registerDefaultNetworkCallback(it) }
        observe(VpnsOfThisApp()) { connectivity.registerNetworkCallback(vpnRequest().build(), it) }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            observe(AllVpns()) {
                val request = vpnRequest().setIncludeOtherUidNetworks(true).build()
                connectivity.registerNetworkCallback(request, it)
            }
        }
        try {
            appOps.startWatchingMode(OP_ACTIVATE_VPN, context.packageName, permission)
        } catch (@Suppress("TooGenericExceptionCaught") error: RuntimeException) {
            Logger.w("Changes of the VPN permission are only noticed later: $error") // Never fatal.
        }
    }

    fun close() {
        appOps.stopWatchingMode(permission)
        while (callbacks.isNotEmpty()) {
            connectivity.unregisterNetworkCallback(callbacks.removeAt(callbacks.lastIndex))
        }
    }

    /** The user opened the app. */
    fun appOpened() = changed(false)

    fun block(): Int =
        when {
            !context.hasVpnPermission() -> CaptureSetUpBlock.NO_PERMISSION
            otherVpnActive() -> CaptureSetUpBlock.OTHER_VPN
            else -> CaptureSetUpBlock.NONE
        }

    @Suppress("DEPRECATION")
    private fun otherVpnActive(): Boolean {
        val present =
            connectivity.allNetworks.mapNotNull { network ->
                connectivity
                    .getNetworkCapabilities(network)
                    ?.takeIf { it.hasTransport(NetworkCapabilities.TRANSPORT_VPN) }
                    ?.let {
                        VpnNetwork(
                            network.networkHandle,
                            isOwn(network, it),
                            network.networkHandle in applying,
                        )
                    }
            }
        return otherVpns.otherAppActive(present)
    }

    /** Note which VPNs are there together with this app's own. */
    private fun rememberCompany() {
        otherVpnActive()
    }

    private fun isOwn(network: Network, capabilities: NetworkCapabilities): Boolean =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            capabilities.ownerUid == Process.myUid()
        } else {
            connectivity.getLinkProperties(network)?.interfaceName in ownInterfaces()
        }

    private fun vpnRequest() =
        NetworkRequest.Builder()
            .removeCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
            .addTransportType(NetworkCapabilities.TRANSPORT_VPN)

    private fun observe(
        callback: ConnectivityManager.NetworkCallback,
        register: (ConnectivityManager.NetworkCallback) -> Unit,
    ) {
        try {
            register(callback)
            callbacks += callback
        } catch (@Suppress("TooGenericExceptionCaught") error: RuntimeException) {
            // Never fatal: the daemon also asks and tries again by itself, only later.
            Logger.w("Network changes will not hasten another set-up: $error")
        }
    }

    private inner class DefaultNetwork : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) = changed(false)
    }

    /** Without further ado, Android only reports networks that apply to this app. */
    private inner class VpnsOfThisApp : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) {
            applying += network.networkHandle
            rememberCompany()
            changed(false)
        }

        override fun onLost(network: Network) {
            applying -= network.networkHandle
            changed(false)
        }
    }

    private inner class AllVpns : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) {
            rememberCompany()
            changed(false)
        }

        override fun onLost(network: Network) = changed(false)
    }
}
