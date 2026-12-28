package net.mullvad.mullvadvpn.lib.grpc.mapper

import mullvad_daemon.management_interface.DnsCheckAnswer as WireAnswer
import mullvad_daemon.management_interface.ToolRouteInfo
import net.mullvad.mullvadvpn.lib.model.DnsCheckAnswer
import net.mullvad.mullvadvpn.lib.model.DnsCheckOutcome
import net.mullvad.mullvadvpn.lib.model.ToolBlockReason
import net.mullvad.mullvadvpn.lib.model.ToolRoute
import net.mullvad.mullvadvpn.lib.model.ToolRouteKind

internal fun ToolRouteInfo.toToolRoute(): ToolRoute =
    ToolRoute(
        kind =
            when (kind) {
                ToolRouteInfo.Kind.WIREGUARD_TUNNEL -> ToolRouteKind.WIREGUARD
                ToolRouteInfo.Kind.LOCAL_WIFI_DIRECT -> ToolRouteKind.LOCAL
                ToolRouteInfo.Kind.MULLVAD_VPN -> ToolRouteKind.MULLVAD
                ToolRouteInfo.Kind.DIRECT_NO_VPN -> ToolRouteKind.DIRECT
                ToolRouteInfo.Kind.BLOCKED -> ToolRouteKind.BLOCKED
                ToolRouteInfo.Kind.MULLVAD_VPN_DNS -> ToolRouteKind.MULLVAD_DNS
                ToolRouteInfo.Kind.SYSTEM_DNS_DIRECT -> ToolRouteKind.SYSTEM_DNS
                ToolRouteInfo.Kind.ROUTE_UNKNOWN -> ToolRouteKind.UNKNOWN
            },
        blockReason = block_reason.toToolBlockReason(),
        range = range,
        rule = rule,
        suffix = suffix,
        relay = relay,
        interfaceName = interface_name,
        wifiName = wifi_name,
        transport = transport,
        captureEpoch = capture_epoch,
        networkHandle = network_handle,
    )

private fun ToolRouteInfo.BlockReason.toToolBlockReason(): ToolBlockReason =
    when (this) {
        ToolRouteInfo.BlockReason.BLOCK_REASON_UNSPECIFIED -> ToolBlockReason.UNSPECIFIED
        ToolRouteInfo.BlockReason.KILL_SWITCH -> ToolBlockReason.KILL_SWITCH
        ToolRouteInfo.BlockReason.WAITING_FOR_MULLVAD -> ToolBlockReason.WAITING_FOR_MULLVAD
        ToolRouteInfo.BlockReason.WIREGUARD_OFF -> ToolBlockReason.WIREGUARD_OFF
        ToolRouteInfo.BlockReason.WIREGUARD_UNAVAILABLE -> ToolBlockReason.WIREGUARD_UNAVAILABLE
        ToolRouteInfo.BlockReason.LOCAL_ICMP_UNSUPPORTED -> ToolBlockReason.LOCAL_ICMP_UNSUPPORTED
        ToolRouteInfo.BlockReason.MULLVAD_CONNECTING -> ToolBlockReason.MULLVAD_CONNECTING
        ToolRouteInfo.BlockReason.MULLVAD_BLOCKED -> ToolBlockReason.MULLVAD_BLOCKED
        ToolRouteInfo.BlockReason.SPLIT_DNS_UNAVAILABLE -> ToolBlockReason.SPLIT_DNS_UNAVAILABLE
        ToolRouteInfo.BlockReason.PRIVATE_DNS -> ToolBlockReason.PRIVATE_DNS
        ToolRouteInfo.BlockReason.NOT_IN_ALLOWED_IPS -> ToolBlockReason.NOT_IN_ALLOWED_IPS
    }

internal fun WireAnswer.toDnsCheckAnswer(): DnsCheckAnswer =
    DnsCheckAnswer(
        ipv6 = ipv6,
        outcome =
            when (outcome) {
                WireAnswer.Outcome.UNAVAILABLE -> DnsCheckOutcome.UNAVAILABLE
                WireAnswer.Outcome.RESPONSE -> DnsCheckOutcome.RESPONSE
                WireAnswer.Outcome.TIMEOUT -> DnsCheckOutcome.TIMEOUT
                WireAnswer.Outcome.BLOCKED -> DnsCheckOutcome.BLOCKED
            },
        responseCode = response_code,
        addresses = addresses,
        latencyMs = latency_ms,
        server = server.takeUnless { outcome == WireAnswer.Outcome.BLOCKED },
        route = route?.toToolRoute() ?: ToolRoute(),
    )
