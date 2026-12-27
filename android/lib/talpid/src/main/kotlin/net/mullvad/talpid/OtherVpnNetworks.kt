package net.mullvad.talpid

/** A VPN network as Android shows it to this app. */
internal data class VpnNetwork(val handle: Long, val own: Boolean, val appliesToThisApp: Boolean)

/**
 * Tells whether another app of this user is the VPN now.
 *
 * Android allows one VPN per user, but also shows the VPNs of other users and profiles. One that
 * does not apply to this app may leave this app out, or belong to somebody else. It belongs to
 * somebody else if it was there together with this app's own VPN. Without that proof, it is taken
 * for another app's VPN, unless the user has a second profile, which often has its own.
 */
internal class OtherVpnNetworks(private val hasOtherProfiles: () -> Boolean) {
    private val ofOtherUsers = mutableSetOf<Long>()

    @Synchronized
    fun otherAppActive(present: List<VpnNetwork>): Boolean {
        ofOtherUsers.retainAll(present.map { it.handle }.toSet())
        val foreign = present.filterNot { it.own }
        if (foreign.size < present.size) {
            ofOtherUsers += foreign.filterNot { it.appliesToThisApp }.map { it.handle }
            return false
        }
        return foreign.any {
            it.appliesToThisApp || (it.handle !in ofOtherUsers && !hasOtherProfiles())
        }
    }
}
