package net.mullvad.talpid

import net.mullvad.talpid.model.CaptureNetworkObservation
import net.mullvad.talpid.model.HomeNetworkObservation

internal object LocalCaptureNetworkBridge {
    @JvmStatic external fun lockdownChanged(registration: Long, enabled: Boolean)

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
