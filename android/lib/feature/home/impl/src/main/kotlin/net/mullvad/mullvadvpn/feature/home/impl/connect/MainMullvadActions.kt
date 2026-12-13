package net.mullvad.mullvadvpn.feature.home.impl.connect

import net.mullvad.mullvadvpn.lib.model.FeatureIndicator

internal data class MainMullvadActions(
    val toggle: () -> Unit,
    val reconnect: () -> Unit,
    val location: (() -> Unit)?,
    val feature: (FeatureIndicator) -> Unit,
    val wireGuardPortSettings: () -> Unit = {},
)
