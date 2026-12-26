package net.mullvad.talpid

import net.mullvad.talpid.model.CaptureNetworkObservation
import net.mullvad.talpid.model.HomeNetworkObservation

internal object LocalCaptureNetworkBridge {
    @JvmStatic external fun lockdownChanged(registration: Long, enabled: Boolean)

    /** [explained]: the user changed something about this app's VPN in Android's settings. */
    @JvmStatic external fun setUpChanged(registration: Long, explained: Boolean)

    @JvmStatic
    external fun homeNetworkChanged(
        registration: Long,
        token: Long,
        observation: HomeNetworkObservation?,
    )

    @JvmStatic
    external fun published(
        registration: Long,
        generation: Long,
        observation: CaptureNetworkObservation,
    )
}
