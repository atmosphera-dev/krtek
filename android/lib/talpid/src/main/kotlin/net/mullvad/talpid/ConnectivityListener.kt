package net.mullvad.talpid

import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.NetworkCapabilities
import java.net.InetAddress
import java.net.NetworkInterface
import kotlin.collections.ArrayList
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.merge
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.plus
import kotlinx.coroutines.runBlocking
import net.mullvad.talpid.model.Connectivity
import net.mullvad.talpid.model.NetworkState
import net.mullvad.talpid.util.RawNetworkState
import net.mullvad.talpid.util.UnderlyingConnectivityStatusResolver
import net.mullvad.talpid.util.activeRawNetworkState
import net.mullvad.talpid.util.defaultRawNetworkStateFlow
import net.mullvad.talpid.util.hasInternetConnectivity
import net.mullvad.talpid.util.resolveConnectivityStatus

class ConnectivityListener(
    private val connectivityManager: ConnectivityManager,
    private val resolver: UnderlyingConnectivityStatusResolver,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
) {
    private lateinit var _isConnected: StateFlow<Connectivity>
    // Used by JNI
    val isConnected
        get() = _isConnected.value

    private val networkReports = NetworkReports()
    private val resetNetworkState: Channel<Unit> = Channel()

    // Used by JNI
    val currentDefaultNetworkState: NetworkState?
        get() = networkReports.current

    // Used by JNI
    val currentDnsServers: ArrayList<InetAddress>
        get() = networkReports.current?.dnsServers ?: ArrayList()

    // Used by JNI under the service's capture monitor.
    @Suppress("Unused")
    fun currentVpnDnsHandle(): Long {
        val network = connectivityManager.activeNetwork ?: return 0L
        return matchingVpnDnsHandle(
            currentDefaultNetworkState?.networkHandle,
            network.networkHandle,
            connectivityManager.getNetworkCapabilities(network),
        )
    }

    // Only the current default whose resolver observation matches may authorize a GeoIP FD.
    @Suppress("Unused")
    fun currentGeoIpInterface(vpn: Boolean): LongArray = geoIpInterface(vpn) ?: longArrayOf()

    private fun geoIpInterface(vpn: Boolean): LongArray? {
        val default = connectivityManager.activeNetwork
        val observed = currentDefaultNetworkState
        val name = default?.let { connectivityManager.getLinkProperties(it)?.interfaceName }
        if (default == null || observed == null || name == null) return null
        val capabilities = connectivityManager.getNetworkCapabilities(default)
        val index = runCatching { NetworkInterface.getByName(name)?.index }.getOrNull() ?: 0
        val matching =
            matchingGeoIpDefault(observed.networkHandle, default.networkHandle, capabilities, vpn)
        val current =
            connectivityManager.activeNetwork == default && currentDefaultNetworkState === observed
        val sameInterface = connectivityManager.getLinkProperties(default)?.interfaceName == name
        return if (index > 0 && matching && current && sameInterface) {
            longArrayOf(default.networkHandle, index.toLong())
        } else null
    }

    @OptIn(FlowPreview::class)
    fun register(scope: CoroutineScope) {
        // Consider implementing retry logic for the flows below, because registering a listener on
        // the default network may fail if the network on Android 11
        // https://issuetracker.google.com/issues/175055271?pli=1
        scope.launch {
            merge(
                    connectivityManager.defaultRawNetworkStateFlow(),
                    resetNetworkState.receiveAsFlow().map { null },
                )
                .map { it?.toNetworkState() }
                .onEach { notifyDefaultNetworkChange(it) }
                .collect { networkReports.report(it) }
        }

        _isConnected =
            connectivityManager
                .hasInternetConnectivity(resolver)
                .onEach { notifyConnectivityChange(it) }
                .stateIn(
                    scope + ioDispatcher,
                    SharingStarted.Eagerly,
                    // Has to happen on IO to avoid NetworkOnMainThreadException, we actually don't
                    // send any traffic just open a socket to detect the IP version.
                    runBlocking(ioDispatcher) {
                        resolveConnectivityStatus(
                            connectivityManager.activeRawNetworkState(),
                            resolver,
                        )
                    },
                )
    }

    /**
     * Invalidates the network state cache. E.g. when the VPN is connected or disconnected, and we
     * know the last known values not to be correct anymore.
     */
    fun invalidateNetworkStateCache() {
        networkReports.invalidate()
    }

    fun networkStateSnapshot(): NetworkReports.Snapshot = networkReports.snapshot()

    /** The VPN did not change after all, so Android may have nothing new to report. */
    fun restoreNetworkStateCache(before: NetworkReports.Snapshot) {
        networkReports.restore(before)
    }

    private fun LinkProperties.dnsServersWithoutFallback(): List<InetAddress> = dnsServers.filter {
        it.hostAddress != TalpidVpnService.FALLBACK_DUMMY_DNS_SERVER
    }

    private fun RawNetworkState.toNetworkState(): NetworkState =
        NetworkState(
            network.networkHandle,
            linkProperties?.routes,
            linkProperties?.dnsServersWithoutFallback(),
        )

    private external fun notifyConnectivityChange(connectivity: Connectivity)

    private external fun notifyDefaultNetworkChange(networkState: NetworkState?)
}

internal fun matchingVpnDnsHandle(
    cached: Long?,
    current: Long,
    capabilities: NetworkCapabilities?,
): Long =
    if (cached == current && capabilities?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true)
        current
    else 0L

internal fun matchingGeoIpDefault(
    cached: Long,
    current: Long,
    capabilities: NetworkCapabilities?,
    vpn: Boolean,
): Boolean =
    cached == current &&
        current > 0L &&
        if (vpn) capabilities?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true
        else capabilities?.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN) == true
