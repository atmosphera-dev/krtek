package net.mullvad.talpid.model

/** The exact selected Home underlay, before joining permission-scoped Wi-Fi identity. */
data class HomeNetworkObservation(
    val handle: Long,
    val transport: Int,
    val addresses: ArrayList<InetNetwork>,
) {
    override fun toString(): String = "HomeNetworkObservation(transport=$transport)"

    companion object {
        const val OTHER = 0
        const val WIFI = 1
        const val ETHERNET = 2
        const val CELLULAR = 3
    }
}
