package net.mullvad.mullvadvpn.feature.settings.impl.tools

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Block
import androidx.compose.material.icons.rounded.VpnKey
import net.mullvad.mullvadvpn.lib.model.DnsCheckAnswer
import net.mullvad.mullvadvpn.lib.model.DnsCheckOutcome
import net.mullvad.mullvadvpn.lib.model.ToolBlockReason
import net.mullvad.mullvadvpn.lib.model.ToolRoute
import net.mullvad.mullvadvpn.lib.model.ToolRouteKind
import net.mullvad.mullvadvpn.lib.ui.resource.R
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Test

class ToolRunnersTest {
    @Test
    fun `ping should choose the platform executable and bound a single echo`() {
        assertEquals(
            listOf("/system/bin/ping", "-c", "1", "-W", "2", "10.4.200.1"),
            pingCommand("10.4.200.1", true),
        )
        assertEquals(
            listOf("/system/bin/ping6", "-c", "1", "-W", "2", "::1"),
            pingCommand("::1", true),
        )
        assertEquals(
            listOf("/system/bin/ping", "-6", "-c", "1", "-W", "2", "::1"),
            pingCommand("::1", false),
        )
    }

    @Test
    fun `validation should accept literal addresses and plain domains without resolving them`() {
        assertEquals(PingTarget.Ip("10.4.200.1"), validatePingTarget(" 10.4.200.1 "))
        assertEquals(PingTarget.Ip("::1"), validatePingTarget("::1"))
        assertEquals(PingTarget.Domain("nas.home"), validatePingTarget("Nas.Home."))
        for (invalid in
            listOf(
                "",
                "--help",
                "a b",
                "example.com:53",
                "https://example.com",
                "a..b",
            )) assertNull(validatePingTarget(invalid))
        assertNull(validateDnsDomain("192.0.2.1"))
        assertNull(validateDnsDomain("::1"))
    }

    @Test
    fun `ping should parse real replies and count only completed sends`() {
        val reply = parsePingProbeOutput(0, "64 bytes: icmp_seq=1 ttl=64 time=14.2 ms", "")
        val timeout = parsePingProbeOutput(1, "1 packets transmitted, 0 received", "")
        val unreachable = parsePingProbeOutput(2, "", "Network is unreachable")

        assertEquals(PingProbe(PingOutcome.REPLY, true, 14.2), reply)
        assertEquals(PingProbe(PingOutcome.TIMEOUT, true), timeout)
        assertEquals(PingProbe(PingOutcome.UNREACHABLE, false), unreachable)
        assertEquals(
            PingSummary(2, 1, 50, 14.2),
            summarizePingProbes(listOf(reply, timeout, unreachable)),
        )
        assertEquals(PingSummary(0, 0, null, null), summarizePingProbes(listOf(unreachable)))
        assertEquals(PingSummary(1, 0, 100, null), summarizePingProbes(listOf(timeout)))
    }

    @Test
    fun `hostname resolution should use successful records and group differing routes`() {
        val direct = ToolRoute(kind = ToolRouteKind.SYSTEM_DNS)
        val home = ToolRoute(kind = ToolRouteKind.WIREGUARD)
        val a =
            DnsCheckAnswer(
                false,
                DnsCheckOutcome.RESPONSE,
                0,
                listOf("192.0.2.10"),
                1,
                "192.0.2.53",
                direct,
            )
        val aaaa =
            DnsCheckAnswer(
                true,
                DnsCheckOutcome.RESPONSE,
                0,
                listOf("2001:db8::1"),
                3,
                "2001:db8::53",
                home,
            )

        assertEquals("192.0.2.10", resolvePingAddress(listOf(a, aaaa)))
        assertEquals("2001:db8::1", resolvePingAddress(listOf(a.copy(responseCode = 2), aaaa)))
        assertNull(resolvePingAddress(listOf(a.copy(outcome = DnsCheckOutcome.BLOCKED))))
        assertEquals(listOf(false, true), dnsRouteDisplays(listOf(a, aaaa)).map { it.family })
        assertEquals(1, dnsRouteDisplays(listOf(a, a.copy(ipv6 = true))).size)
        assertEquals(R.string.tools_route_system_dns, formatToolRoute(direct))
        assertEquals(R.string.tools_route_wireguard, formatToolRoute(home))
    }

    @Test
    fun `DNS status should distinguish a local refusal from a wire SERVFAIL`() {
        val route = ToolRoute(kind = ToolRouteKind.SYSTEM_DNS)
        val answer =
            DnsCheckAnswer(
                false,
                DnsCheckOutcome.RESPONSE,
                2,
                emptyList(),
                12L,
                "192.0.2.53",
                route,
            )
        val refusal =
            answer.copy(
                outcome = DnsCheckOutcome.BLOCKED,
                server = null,
                route = ToolRoute(ToolRouteKind.BLOCKED, ToolBlockReason.SPLIT_DNS_UNAVAILABLE),
            )

        assertEquals(
            R.string.tools_dns_servfail,
            dnsStatusLabel(answer.responseCode, answer.outcome),
        )
        assertEquals(
            R.string.tools_dns_servfail,
            dnsStatusLabel(refusal.responseCode, refusal.outcome),
        )
        assertEquals(R.string.tools_dns_servfail_detail, dnsStatusDetail(answer))
        assertEquals(R.string.tools_dns_split_servfail_detail, dnsStatusDetail(refusal))
        assertEquals(R.string.tools_route_blocked, dnsStatusLabel(null, DnsCheckOutcome.BLOCKED))
        assertEquals(R.string.tools_dns_rcode, dnsStatusLabel(4, DnsCheckOutcome.RESPONSE))
    }

    @Test
    fun `route icon should distinguish a refusal from a tunnel`() {
        assertEquals(Icons.Rounded.Block, toolRouteIcon(ToolRouteKind.BLOCKED))
        assertEquals(Icons.Rounded.VpnKey, toolRouteIcon(ToolRouteKind.WIREGUARD))
    }
}
