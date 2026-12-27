package net.mullvad.mullvadvpn.lib.grpc

import mullvad_daemon.management_interface.DnsCheckAnswer
import mullvad_daemon.management_interface.ToolRouteInfo
import net.mullvad.mullvadvpn.lib.grpc.mapper.toDnsCheckAnswer
import net.mullvad.mullvadvpn.lib.grpc.mapper.toToolRoute
import net.mullvad.mullvadvpn.lib.model.DnsCheckOutcome
import net.mullvad.mullvadvpn.lib.model.ToolBlockReason
import net.mullvad.mullvadvpn.lib.model.ToolRouteKind
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Test

class ToolRouteMapperTest {
    @Test
    fun `route should retain epochs and observed details`() {
        val route =
            ToolRouteInfo(
                    kind = ToolRouteInfo.Kind.WIREGUARD_TUNNEL,
                    range = "10.4.200.0/24",
                    relay = "Stockholm, Sweden",
                    capture_epoch = 77,
                    network_handle = 89,
                )
                .toToolRoute()

        assertEquals(ToolRouteKind.WIREGUARD, route.kind)
        assertEquals("10.4.200.0/24", route.range)
        assertEquals("Stockholm, Sweden", route.relay)
        assertEquals(77L, route.captureEpoch)
        assertEquals(89L, route.networkHandle)
        assertNull(route.interfaceName)
    }

    @Test
    fun `every reason to block should keep its name`() {
        for (reason in ToolRouteInfo.BlockReason.entries) {
            val route = ToolRouteInfo(block_reason = reason).toToolRoute()
            assertEquals(reason.name.removePrefix("BLOCK_REASON_"), route.blockReason.name)
        }
    }

    @Test
    fun `blocked result should never display an upstream server`() {
        val answer =
            DnsCheckAnswer(
                    outcome = DnsCheckAnswer.Outcome.BLOCKED,
                    response_code = 2,
                    server = "10.4.200.53",
                    route =
                        ToolRouteInfo(
                            kind = ToolRouteInfo.Kind.BLOCKED,
                            block_reason = ToolRouteInfo.BlockReason.SPLIT_DNS_UNAVAILABLE,
                        ),
                )
                .toDnsCheckAnswer()

        assertEquals(DnsCheckOutcome.BLOCKED, answer.outcome)
        assertEquals(ToolBlockReason.SPLIT_DNS_UNAVAILABLE, answer.route.blockReason)
        assertEquals(2, answer.responseCode)
        assertNull(answer.server)
    }
}
