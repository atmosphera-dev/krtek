package net.mullvad.mullvadvpn.feature.lansharing.impl

import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import net.mullvad.mullvadvpn.lib.model.HomeConditionMode
import net.mullvad.mullvadvpn.lib.model.HomeConditionNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionTransport
import net.mullvad.mullvadvpn.lib.model.HomeConditions
import net.mullvad.mullvadvpn.lib.model.SsidIdentity
import net.mullvad.mullvadvpn.lib.model.normalizeIpv4Cidr
import org.junit.jupiter.api.Test

class HomeConditionsDraftTest {
    @Test
    fun `should normalize host bits without narrowing the prefix range`() {
        assertEquals("10.4.200.0/26", normalizeIpv4Cidr(" 10.4.200.42/26 "))
        assertEquals("0.0.0.0/0", normalizeIpv4Cidr("192.168.122.2/0"))
        assertEquals("10.4.200.42/32", normalizeIpv4Cidr("10.4.200.42/32"))
        listOf("fe80::/64", "10.4.200.42", "256.4.200.42/24", "10.4.200.42/33").forEach {
            assertNull(normalizeIpv4Cidr(it))
        }
    }

    @Test
    fun `should add exact names and canonical CIDRs without losing pending input`() {
        val first = HomeConditionsDraft(HomeConditions(enabled = true))
        assertEquals(R.string.home_conditions_add_condition, first.saveProblem)
        assertEquals(R.string.home_conditions_invalid_ssid, first.addSsid().ssidError)
        val entered = first.copy(ssidText = " Home Wi-Fi ")
        assertEquals(R.string.home_conditions_pending_input, entered.saveProblem)
        val wifi = entered.addSsid()
        assertEquals(" Home Wi-Fi ", wifi.conditions.ssids.single().displayText())
        assertNull(wifi.saveProblem)
        assertEquals(
            R.string.home_conditions_duplicate,
            wifi.copy(ssidText = " Home Wi-Fi ").addSsid().ssidError,
        )
        assertEquals(2, wifi.copy(ssidText = " home wi-fi ").addSsid().conditions.ssids.size)
        assertEquals(R.string.home_conditions_invalid_cidr, wifi.addCidr("nope").cidrError)
        val cidr = wifi.addCidr("10.4.200.42/26")
        assertEquals(listOf("10.4.200.0/26"), cidr.conditions.cidrs)
        val duplicate = cidr.copy(cidrText = "10.4.200.61/26").addCidr()
        assertEquals(R.string.home_conditions_duplicate, duplicate.cidrError)
        assertEquals("10.4.200.61/26", duplicate.cidrText)
    }

    @Test
    fun `should use the assigned prefix for the shortcut and the host for matching`() {
        val wifi = HomeConditionNetwork(HomeConditionTransport.Wifi, null, listOf("10.4.200.42/26"))
        val ssid = checkNotNull(SsidIdentity.fromUserText("Home Wi-Fi"))
        val conditions =
            HomeConditions(enabled = true, ssids = listOf(ssid), cidrs = listOf("10.4.200.42/32"))
        val draft = HomeConditionsDraft(conditions)
        assertEquals("10.4.200.0/26", currentWifiSubnet(wifi))
        assertNull(currentWifiSubnet(wifi.copy(transport = HomeConditionTransport.Ethernet)))
        assertEquals(
            HomeDraftPreview(HomeDraftMatch.Match, false),
            evaluateDraftPreview(draft, wifi),
        )
        val unknown = wifi.copy(addresses = emptyList())
        assertEquals(
            HomeDraftPreview(HomeDraftMatch.Unknown, true),
            evaluateDraftPreview(draft, unknown),
        )
        val cell = wifi.copy(transport = HomeConditionTransport.Cellular)
        val connect =
            draft.copy(conditions = conditions.copy(mode = HomeConditionMode.ConnectOnlyOnMatch))
        assertTrue(evaluateDraftPreview(connect, wifi).requestsConnection)
        assertFalse(evaluateDraftPreview(connect, unknown).requestsConnection)
        assertEquals(
            HomeDraftPreview(HomeDraftMatch.NoMatch, false),
            evaluateDraftPreview(connect, cell),
        )
        assertEquals(HomeDraftMatch.WaitingForNetwork, evaluateDraftPreview(connect, null).match)
    }
}
