package net.mullvad.talpid

import net.mullvad.talpid.model.NetworkState

/**
 * The default network as Android reported it. Android reports changes only, so a report that is
 * forgotten by mistake does not come again.
 */
class NetworkReports {
    /** The state before something that may turn out not to change the network. */
    class Snapshot internal constructor(internal val known: NetworkState?, internal val count: Long)

    @Volatile
    var current: NetworkState? = null
        private set

    private var last: NetworkState? = null
    private var count = 0L

    /** Android's own word, also when it is that there is no network. */
    @Synchronized
    fun report(network: NetworkState?) {
        count++
        last = network
        current = network
    }

    /** The network is about to change, so what Android said is no longer true. */
    @Synchronized
    fun invalidate() {
        current = null
    }

    @Synchronized fun snapshot() = Snapshot(current, count)

    /** Nothing changed after all: go back, unless Android has reported something since. */
    @Synchronized
    fun restore(before: Snapshot) {
        current = if (before.count == count) before.known else last
    }
}
