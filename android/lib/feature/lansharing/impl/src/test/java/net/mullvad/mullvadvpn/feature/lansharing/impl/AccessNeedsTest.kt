package net.mullvad.mullvadvpn.feature.lansharing.impl

import java.util.UUID
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import net.mullvad.mullvadvpn.feature.lansharing.impl.LocalNetworkSharingSideEffect.RequestLocalAccess
import net.mullvad.mullvadvpn.feature.lansharing.impl.LocalNetworkSharingSideEffect.RequestWifiNames
import net.mullvad.mullvadvpn.lib.model.GroupNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionGroup
import net.mullvad.mullvadvpn.lib.model.HomeConditionMode
import net.mullvad.mullvadvpn.lib.model.HomeConditions
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.LocalBypassRule
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.LocalRuleInactiveReason
import net.mullvad.mullvadvpn.lib.model.SsidIdentity
import org.junit.jupiter.api.Test

class AccessNeedsTest {
    private val wifi = listOf(checkNotNull(SsidIdentity.fromUserText("Home")))
    private val names =
        HomeConditions(
            enabled = true,
            groups = listOf(HomeConditionGroup(GroupNetwork.Wifi(wifi.single()))),
        )
    private val ranges =
        HomeConditions(
            enabled = true,
            groups = listOf(HomeConditionGroup(GroupNetwork.Any, "10.4.0.0/16")),
        )
    private val plainRule =
        checkNotNull(LocalRuleDraft(UUID.randomUUID().toString(), addresses = "10.0.0.0/8").rule())
    private val wifiRule = plainRule.copy(id = UUID.randomUUID(), ssidIds = wifi)

    private fun home(enabled: Boolean, conditions: HomeConditions) =
        LocalNetworkAccess(
            homeTunnels =
                listOf(
                    HomeTunnel(
                        id = UUID(0, 1),
                        enabled = enabled,
                        routedPrefixes = listOf("10.0.0.0/24"),
                        peer =
                            HomeTunnel.Peer(
                                listOf("10.0.0.0/24"),
                                "home.example",
                                51820,
                                List(32) { 1.toByte() },
                                null,
                            ),
                        network = HomeTunnel.Network(listOf("10.0.0.2/24"), null, emptyList()),
                        secretRef = UUID(0, 2),
                        conditions = conditions,
                    )
                )
        )

    @Test
    fun `should ask when conditions with a wifi name are saved or their tunnel is turned on`() {
        assertEquals(
            RequestWifiNames,
            accessRequestFor(home(false, HomeConditions()), home(false, names)),
        )
        assertEquals(RequestWifiNames, accessRequestFor(home(false, names), home(true, names)))
        val edited = names.copy(mode = HomeConditionMode.ConnectOnlyOnMatch)
        assertEquals(RequestWifiNames, accessRequestFor(home(true, names), home(true, edited)))
    }

    @Test
    fun `should not ask for ranges disabled conditions or turning off`() {
        assertNull(accessRequestFor(home(false, HomeConditions()), home(true, ranges)))
        assertNull(accessRequestFor(home(true, names), home(true, names.copy(enabled = false))))
        assertNull(accessRequestFor(home(true, names), home(false, names)))
        assertNull(accessRequestFor(home(true, names), LocalNetworkAccess()))
    }

    @Test
    fun `should not ask again for an unrelated change`() {
        val before = home(true, names)
        assertNull(accessRequestFor(before, before.copy(skipLocalRulesForExcludedApps = false)))
    }

    @Test
    fun `should ask for what enabled rules need when local rules are turned on`() {
        fun turnOn(vararg rules: LocalBypassRule) =
            LocalNetworkAccess(rules = rules.toList()).let {
                accessRequestFor(it, it.copy(enabled = true))
            }
        assertEquals(RequestLocalAccess(true), turnOn(plainRule, wifiRule))
        assertEquals(RequestLocalAccess(false), turnOn(plainRule))
        assertEquals(
            RequestLocalAccess(false),
            turnOn(plainRule, wifiRule.copy(enabled = false)),
        )
        assertNull(turnOn(wifiRule.copy(enabled = false)))
        assertNull(turnOn())
        val on = LocalNetworkAccess(enabled = true, rules = listOf(wifiRule))
        assertNull(accessRequestFor(on, on.copy(enabled = false)))
    }

    @Test
    fun `should offer a fix for missing permission and for location being off`() {
        assertEquals(
            listOf(
                LocalRuleInactiveReason.LocalPermissionMissing,
                LocalRuleInactiveReason.LocationPermissionMissing,
                LocalRuleInactiveReason.BackgroundLocationMissing,
                LocalRuleInactiveReason.LocationOff,
            ),
            LocalRuleInactiveReason.entries.filter { it.canBeAllowed() },
        )
        assertFalse((null as LocalRuleInactiveReason?).canBeAllowed())
    }
}
