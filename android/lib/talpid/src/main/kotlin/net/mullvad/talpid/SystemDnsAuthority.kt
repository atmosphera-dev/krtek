package net.mullvad.talpid

import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Build
import co.touchlab.kermit.Logger
import java.io.IOException
import java.net.Inet4Address
import java.net.InetAddress
import kotlinx.coroutines.CoroutineScope
import net.mullvad.talpid.model.HomeNetworkObservation
import net.mullvad.talpid.model.InetNetwork
import net.mullvad.talpid.model.SystemDnsSnapshot

/** Sole system-DNS socket authority. Never accepts the VPN's resolver list. */
internal class SystemDnsAuthority(
    private val lockdown: () -> Boolean,
    private val protect: (Int) -> Boolean,
    private val supported: Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q,
    private val localNetwork: () -> Long? = { null },
    private val observeForDaemon: Boolean = false,
) : ConnectivityManager.NetworkCallback() {
    private var token = 1L
    private var connectivity: ConnectivityManager? = null
    private var request: NetworkRequest? = null
    private var closed = false
    private val networks = mutableMapOf<Network, Observation>()
    private val initial = StartupNetworkInventory<Network>()
    private var selected: Binding? = null
    private var ambiguous: Map<Network, Observation> = emptyMap()
    private var homeObservation: HomeNetworkObservation? = null
    private var homeSelection: ((Long, HomeNetworkObservation?) -> Unit)? = null

    @Synchronized
    @Suppress("DEPRECATION") // The enumeration is only a fence, never a source of candidates.
    fun register(manager: ConnectivityManager, scope: CoroutineScope) {
        check(connectivity == null && !closed)
        if (!supported && !observeForDaemon) return
        connectivity = manager
        val passive =
            NetworkRequest.Builder()
                .addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
                .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
                // Android implicitly requires this for our unprivileged passive listen.
                .addCapability(NetworkCapabilities.NET_CAPABILITY_FOREGROUND)
                .build()
        request = passive
        manager.registerNetworkCallback(passive, this)
        initial.add(
            manager.allNetworks.filter {
                manager.getNetworkCapabilities(it)?.let { caps -> eligible(caps, passive) } == true
            }
        )
        refresh()
        initial.start(scope) { first ->
            synchronized(this) {
                if (initial.pending) {
                    val stillPossible = manager.startupMatch { eligible(it, passive) }
                    initial.removeIf { !stillPossible(it) }
                    refresh()
                    if (first && initial.pending)
                        Logger.w("System DNS startup ambiguous: matching networks did not report")
                }
                initial.pending
            }
        }
    }

    @Synchronized
    fun close() {
        closed = true
        networks.clear()
        initial.clear()
        refresh()
        connectivity?.unregisterNetworkCallback(this)
        connectivity = null
    }

    @Synchronized
    override fun onAvailable(network: Network) {
        if (!closed) networks[network] = Observation()
        refresh()
    }

    @Synchronized
    override fun onLinkPropertiesChanged(network: Network, linkProperties: LinkProperties) {
        networks[network]?.let { observation ->
            val index =
                try {
                    linkProperties.interfaceName?.let {
                        java.net.NetworkInterface.getByName(it)?.index
                    } ?: 0
                } catch (_: java.net.SocketException) {
                    0
                }
            networks[network] =
                observation.copy(
                    binding = Binding(network, linkProperties.dnsServers.toList(), index),
                    addresses = usableHomeAddresses(linkProperties),
                )
            refresh()
        }
    }

    @Synchronized
    override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) {
        networks[network]?.let {
            networks[network] =
                it.copy(
                    candidate =
                        SystemDnsCandidate(
                            network.networkHandle,
                            capabilities.hasCapability(
                                NetworkCapabilities.NET_CAPABILITY_VALIDATED
                            ),
                            AndroidLocalNetworkSource.localTransport(capabilities) != 0,
                        ),
                    eligible = eligible(capabilities, request),
                    transport = homeTransport(capabilities),
                )
            refresh()
        }
    }

    @Synchronized
    override fun onLost(network: Network) {
        networks.remove(network)
        initial.remove(network)
        refresh()
    }

    @Synchronized fun snapshot(): SystemDnsSnapshot? = if (supported) ownSnapshot() else null

    @Synchronized
    fun ownSnapshot(forProbe: Boolean = false): SystemDnsSnapshot? {
        refresh()
        return selected?.let {
            SystemDnsSnapshot(
                token,
                ArrayList(it.resolvers),
                it.interfaceIndex,
                forProbe && permitsPlaintextProbe(connectivity, it.network, requirePhysical = true),
                it.network.networkHandle,
                if (forProbe)
                    runCatching { transportName(connectivity?.getNetworkCapabilities(it.network)) }
                        .getOrNull()
                else null,
            )
        }
    }

    internal val selectedNetwork: Network?
        @Synchronized get() = selected?.network

    /** Reply-only capability: no selected network, no protect/bind permission. */
    @Synchronized
    fun failureToken(): Long {
        refresh()
        return if (
            supported && ambiguous.isNotEmpty() && runCatching { !lockdown() }.getOrDefault(false)
        )
            token
        else 0L
    }

    private fun refresh() {
        initial.removeIf { networks[it]?.complete == true }
        val candidates = networks.values.filter { it.eligible && it.complete }
        val ready =
            (supported || observeForDaemon) &&
                !closed &&
                !initial.pending &&
                networks.values.all { it.complete }
        val handle =
            if (ready)
                selectSystemDnsNetwork(candidates.mapNotNull { it.candidate }, localNetwork())
            else null
        val chosen = candidates.singleOrNull { it.candidate?.handle == handle }
        val next = chosen?.binding
        val observed = chosen?.homeObservation()
        val tied =
            if (ready && next == null && candidates.size > 1)
                candidates.associateBy { checkNotNull(it.binding).network }
            else emptyMap()
        if (selected != next || ambiguous != tied || homeObservation != observed) {
            token++
            selected = next
            ambiguous = tied
            homeObservation = observed
            homeSelection?.invoke(token, observed)
        }
    }

    /** Same selector and incarnation as daemon DNS, without granting captured DNS I/O. */
    var homeSelectionObserver: ((Long, HomeNetworkObservation?) -> Unit)?
        @Synchronized get() = homeSelection
        @Synchronized
        set(observer) {
            homeSelection = null
            refresh()
            homeSelection = observer
            observer?.invoke(token, homeObservation)
        }

    fun resolveHome(expected: Long, host: String): ByteArray? {
        val network =
            synchronized(this) {
                if (current(expected, own = true)) selected?.network else null
            } ?: return null
        // Android's per-Network resolver may block. Never hold the observer's lock.
        val address =
            try {
                network.getAllByName(host).firstOrNull()?.address
            } catch (_: IOException) {
                null
            } catch (_: RuntimeException) {
                null
            }
        return address?.takeIf { current(expected, own = true) }
    }

    @Synchronized
    fun current(expected: Long, own: Boolean = false): Boolean {
        refresh()
        return selected != null && token == expected && (own || supported && !lockdown())
    }

    fun prepare(fd: Int, expected: Long): Int = prepareSelected(fd, expected, own = false)

    fun prepareOwn(fd: Int, expected: Long): Int = prepareSelected(fd, expected, own = true)

    private data class Binding(
        val network: Network,
        val resolvers: List<InetAddress>,
        val interfaceIndex: Int,
    )

    private data class Observation(
        val candidate: SystemDnsCandidate? = null,
        val eligible: Boolean = false,
        val binding: Binding? = null,
        val addresses: List<InetNetwork> = emptyList(),
        val transport: Int = HomeNetworkObservation.OTHER,
    ) {
        val complete: Boolean
            get() = candidate != null && binding != null

        fun homeObservation(): HomeNetworkObservation? {
            val handle = candidate?.handle ?: return null
            val lan =
                transport == HomeNetworkObservation.WIFI ||
                    transport == HomeNetworkObservation.ETHERNET
            return HomeNetworkObservation(
                handle,
                transport,
                if (lan) ArrayList(addresses) else arrayListOf(),
            )
        }
    }

    companion object {
        internal fun homeTransport(capabilities: NetworkCapabilities): Int =
            when {
                capabilities.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) ->
                    HomeNetworkObservation.CELLULAR
                capabilities.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) ->
                    HomeNetworkObservation.WIFI
                capabilities.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) ->
                    HomeNetworkObservation.ETHERNET
                else -> HomeNetworkObservation.OTHER
            }

        internal fun usableHomeAddresses(links: LinkProperties): List<InetNetwork> =
            links.linkAddresses.mapNotNull { link ->
                val address = link.address
                if (
                    address is Inet4Address &&
                        !address.isLinkLocalAddress &&
                        AndroidLocalNetworkSource.usablePhysicalAddress(link)
                ) {
                    InetNetwork(address, link.prefixLength.toShort())
                } else null
            }

        private fun SystemDnsAuthority.prepareSelected(fd: Int, expected: Long, own: Boolean): Int {
            val network =
                synchronized(this) { if (current(expected, own)) selected?.network else null }
                    ?: return LocalSocketPreparation.STALE
            // The caller owns the unconnected FD; selection and loss can proceed during setup.
            val result = LocalSocketPreparation.prepare(fd, network, protect)
            return if (current(expected, own)) result else LocalSocketPreparation.STALE
        }

        private fun eligible(capabilities: NetworkCapabilities, request: NetworkRequest?): Boolean =
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R && request != null)
                requestedModern(capabilities, request)
            else requestedLegacy(capabilities)

        /** Initial enumeration must match the passive request, including its platform defaults. */
        @androidx.annotation.RequiresApi(Build.VERSION_CODES.R)
        internal fun requestedModern(
            capabilities: NetworkCapabilities,
            request: NetworkRequest,
        ): Boolean =
            !capabilities.hasTransport(NetworkCapabilities.TRANSPORT_VPN) &&
                request.canBeSatisfiedBy(capabilities)

        internal fun requestedLegacy(capabilities: NetworkCapabilities): Boolean =
            !capabilities.hasTransport(NetworkCapabilities.TRANSPORT_VPN) &&
                capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN) &&
                capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) &&
                capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_FOREGROUND) &&
                capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_TRUSTED) &&
                capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_RESTRICTED)
    }
}

internal fun permitsPlaintextProbe(properties: LinkProperties?): Boolean =
    properties != null && !properties.isPrivateDnsActive && properties.privateDnsServerName == null

/** Re-read policy for diagnostic I/O; stale link callbacks cannot permit plaintext. */
internal fun permitsPlaintextProbe(
    manager: ConnectivityManager?,
    physical: Network?,
    requirePhysical: Boolean,
): Boolean = runCatching {
    val active = manager?.activeNetwork
    val activeLinks = active?.let { manager.getLinkProperties(it) }
    permitsPlaintextProbe(activeLinks) &&
        (!requirePhysical ||
            physical != null &&
                (physical == active || permitsPlaintextProbe(manager?.getLinkProperties(physical))))
}
    .getOrDefault(false)

internal fun transportName(capabilities: NetworkCapabilities?): String? =
    when {
        capabilities == null -> null
        capabilities.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> "wifi"
        capabilities.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> "ethernet"
        capabilities.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> "cellular"
        else -> null
    }

@Suppress("DEPRECATION") // Only use the inventory to prove absence or a definite mismatch.
private fun ConnectivityManager.startupMatch(
    matches: (NetworkCapabilities) -> Boolean
): (Network) -> Boolean {
    val enumerated = runCatching { allNetworks.toSet() }.getOrNull()
    return { network ->
        enumerated == null ||
            network in enumerated &&
                runCatching { getNetworkCapabilities(network)?.let(matches) }.getOrNull() != false
    }
}
