package net.mullvad.mullvadvpn.feature.lansharing.impl

import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess

/**
 * The access to ask for once [after] has replaced [before], or null if the change turned on or
 * edited nothing that needs it. Saving a Local rule asks separately, for that rule only.
 */
internal fun accessRequestFor(
    before: LocalNetworkAccess,
    after: LocalNetworkAccess,
): LocalNetworkSharingSideEffect? {
    val rules = after.rules.filter { it.enabled }
    return when {
        after.enabled && !before.enabled && rules.isNotEmpty() ->
            LocalNetworkSharingSideEffect.RequestLocalAccess(rules.any { it.ssidIds.isNotEmpty() })
        turnsOnWifiNames(before, after) -> LocalNetworkSharingSideEffect.RequestWifiNames
        else -> null
    }
}

private fun turnsOnWifiNames(before: LocalNetworkAccess, after: LocalNetworkAccess): Boolean {
    val old = before.homeTunnels.singleOrNull()
    val new = after.homeTunnels.singleOrNull() ?: return false
    val turnedOn = new.enabled && old?.enabled != true
    return new.conditions.usesWifiNames && (turnedOn || new.conditions != old?.conditions)
}
