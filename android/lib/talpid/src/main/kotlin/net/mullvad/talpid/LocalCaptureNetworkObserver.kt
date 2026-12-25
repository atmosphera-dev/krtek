package net.mullvad.talpid

import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Build
import android.os.Process
import net.mullvad.talpid.model.CaptureNetworkObservation
import net.mullvad.talpid.model.CaptureRoute
import net.mullvad.talpid.model.InetNetwork

/**
 * One registration per established capture. It never queries the default network.
 *
 * With [lossOnly] nobody waits for the observation: only a loss counts, and an observer that cannot
 * work is not a loss.
 */
internal class LocalCaptureNetworkObserver(
    private val connectivity: ConnectivityManager,
    private val registration: Long,
    private val generation: Long,
    private val lossOnly: Boolean = false,
    private val publish: (Long, Long, CaptureNetworkObservation) -> Unit =
        LocalCaptureNetworkBridge::published,
) {
    private class Entry(
        var capabilitiesSeen: Boolean = false,
        var vpn: Boolean = false,
        var ownerUid: Int? = null,
        var links: CaptureNetworkObservation? = null,
    )

    private val lock = Any()
    private val entries = linkedMapOf<Long, Entry>()
    private var callback: ConnectivityManager.NetworkCallback? = null
    private var expectedInterface: String? = null
    private var pinnedHandle: Long? = null
    private var latest: CaptureNetworkObservation? = null
    private var closed = false

    val interfaceName: String?
        get() = synchronized(lock) { expectedInterface }

    fun start(): Unit =
        synchronized(lock) {
            check(callback == null && !closed)
            val next = CaptureCallback()
            callback = next
            try {
                val request =
                    NetworkRequest.Builder()
                        .removeCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
                        .addTransportType(NetworkCapabilities.TRANSPORT_VPN)
                        .build()
                connectivity.registerNetworkCallback(request, next)
            } catch (_: RuntimeException) {
                fail()
            }
        }

    /** Called only after Rust binds the actual borrowed descriptor's interface. */
    fun bind(interfaceName: String): Boolean =
        synchronized(lock) {
            if (closed || expectedInterface != null || interfaceName.isEmpty()) return false
            expectedInterface = interfaceName
            offerCandidate()
            true
        }

    /** Revocation is independent of fallible Android callback cleanup. */
    fun invalidate(): Unit =
        synchronized(lock) {
            if (!closed) {
                closed = true
                entries.clear()
                latest?.let { emit(it.copy(networkHandle = 0, fresh = false, lost = true)) }
                    ?: run { if (lossOnly) emit(unidentifiedLoss()) }
            }
        }

    /** Invalidate before unregister. An unregister error retains its retry obligation. */
    fun close(): Unit =
        synchronized(lock) {
            invalidate()
            callback?.let {
                try {
                    connectivity.unregisterNetworkCallback(it)
                } catch (_: IllegalArgumentException) {
                    // Registration may have failed before Android retained the callback.
                }
            }
            callback = null
        }

    private fun owns(entry: Entry) =
        entry.vpn &&
            (Build.VERSION.SDK_INT < Build.VERSION_CODES.R || entry.ownerUid == Process.myUid())

    private fun offerCandidate() {
        if (pinnedHandle != null || expectedInterface == null) return
        val candidate =
            entries.values.singleOrNull {
                it.capabilitiesSeen && owns(it) && it.links?.interfaceName == expectedInterface
            }
        candidate?.links?.let { links ->
            pinnedHandle = links.networkHandle
            emit(links.copy(ownerUid = candidate.ownerUid, fresh = true))
        }
    }

    private fun observe(entry: Entry) {
        val links = entry.links ?: return
        if (!entry.capabilitiesSeen) return
        if (pinnedHandle == links.networkHandle) {
            emit(links.copy(ownerUid = entry.ownerUid, fresh = owns(entry)))
        } else {
            offerCandidate()
        }
    }

    private fun retireAgent(handle: Long) {
        if (closed) return
        entries.remove(handle)
        if (pinnedHandle == handle) {
            pinnedHandle = null
            latest?.let { emit(it.copy(fresh = false, lost = true)) }
        }
        offerCandidate()
    }

    private fun emit(observation: CaptureNetworkObservation) {
        if (latest == observation) return
        latest = observation
        publish(registration, generation, observation)
    }

    private fun fail() {
        closed = true
        entries.clear()
        if (!lossOnly) emit(unidentifiedLoss())
    }

    private fun unidentifiedLoss() =
        CaptureNetworkObservation(
            0,
            "",
            expectedInterface.orEmpty(),
            null,
            arrayListOf(),
            arrayListOf(),
            arrayListOf(),
            null,
            fresh = false,
            lost = true,
            apiLevel = Build.VERSION.SDK_INT,
        )

    private inner class CaptureCallback : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network): Unit =
            synchronized(lock) {
                if (!closed && network.networkHandle !in entries) {
                    if (entries.size == MAX_NETWORKS) fail()
                    else entries[network.networkHandle] = Entry()
                }
            }

        override fun onCapabilitiesChanged(
            network: Network,
            capabilities: NetworkCapabilities,
        ): Unit =
            synchronized(lock) {
                entries[network.networkHandle]?.let {
                    it.capabilitiesSeen = true
                    it.vpn = capabilities.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
                    it.ownerUid =
                        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) capabilities.ownerUid
                        else null
                    observe(it)
                }
            }

        override fun onLinkPropertiesChanged(network: Network, links: LinkProperties): Unit =
            synchronized(lock) {
                entries[network.networkHandle]?.let {
                    it.links =
                        CaptureNetworkObservation(
                            networkHandle = network.networkHandle,
                            network = network.toString(),
                            interfaceName = links.interfaceName.orEmpty(),
                            ownerUid = null,
                            routes = ArrayList(links.routes.map(::route)),
                            addresses =
                                ArrayList(
                                    links.linkAddresses.map { address ->
                                        InetNetwork(address.address, address.prefixLength.toShort())
                                    }
                                ),
                            dnsServers = ArrayList(links.dnsServers),
                            mtu =
                                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) links.mtu
                                else null,
                            fresh = false,
                            lost = false,
                            apiLevel = Build.VERSION.SDK_INT,
                        )
                    observe(it)
                }
            }

        override fun onLost(network: Network): Unit =
            synchronized(lock) { retireAgent(network.networkHandle) }
    }

    companion object {
        private const val MAX_NETWORKS = 16

        private fun route(route: android.net.RouteInfo) =
            CaptureRoute(
                InetNetwork(route.destination.address, route.destination.prefixLength.toShort()),
                route.gateway?.takeUnless { it.isAnyLocalAddress },
                route.`interface`.orEmpty(),
                // A missing public property is represented as absent, never as
                // a guessed route type. Native comparison pins this API level.
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) route.type else null,
            )
    }
}
