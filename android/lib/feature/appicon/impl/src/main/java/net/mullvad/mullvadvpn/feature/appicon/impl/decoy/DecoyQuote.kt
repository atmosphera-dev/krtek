package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import kotlinx.serialization.Serializable

@Serializable internal data class DecoyQuote(val text: String, val author: String? = null)
