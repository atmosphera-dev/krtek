package net.mullvad.talpid

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Initial inventory is only a fence. The subscriber owns its lock and callback records. */
internal class StartupNetworkInventory<N> {
    private val waiting = mutableSetOf<N>()
    private var job: Job? = null

    val pending: Boolean
        get() = waiting.isNotEmpty()

    fun add(networks: Collection<N>) {
        waiting.addAll(networks)
    }

    fun remove(network: N) = removeIf { it == network }

    fun removeIf(confirmed: (N) -> Boolean) {
        waiting.removeAll(confirmed)
        if (!pending) clear()
    }

    fun clear() {
        waiting.clear()
        job?.cancel()
        job = null
    }

    /** Wake the subscriber even if Android cannot deliver a callback for a departed member. */
    fun start(scope: CoroutineScope, recheck: (first: Boolean) -> Boolean) {
        if (!pending) return
        job = scope.launch {
            delay(STARTUP_NETWORK_GRACE_MS)
            if (!recheck(true)) return@launch
            do {
                delay(SILENT_NETWORK_RECHECK_MS)
            } while (recheck(false))
        }
    }
}

internal const val STARTUP_NETWORK_GRACE_MS = 500L
private const val SILENT_NETWORK_RECHECK_MS = 5_000L
