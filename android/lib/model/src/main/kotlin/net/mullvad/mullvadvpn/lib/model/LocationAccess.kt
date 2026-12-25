package net.mullvad.mullvadvpn.lib.model

/** The location access Android currently gives the app, including the device's Location switch. */
data class LocationAccess(
    val coarse: Boolean,
    val fine: Boolean,
    val background: Boolean,
    val switchedOn: Boolean,
) {
    /** Enough for a local forecast while the app is open. */
    val approximate: Boolean
        get() = coarse || fine

    /** Android treats Wi-Fi names as precise location, and the VPN service reads them any time. */
    val wifiNames: Boolean
        get() = coarse && fine && background && switchedOn
}
