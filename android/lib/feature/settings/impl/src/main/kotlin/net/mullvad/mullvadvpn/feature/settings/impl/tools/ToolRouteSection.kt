package net.mullvad.mullvadvpn.feature.settings.impl.tools

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Block
import androidx.compose.material.icons.rounded.DeviceHub
import androidx.compose.material.icons.rounded.Language
import androidx.compose.material.icons.rounded.VpnKey
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDirection
import net.mullvad.mullvadvpn.lib.model.ToolBlockReason
import net.mullvad.mullvadvpn.lib.model.ToolRoute
import net.mullvad.mullvadvpn.lib.model.ToolRouteKind
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.SectionHeading
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive

internal fun formatToolRoute(route: ToolRoute): Int =
    when (route.kind) {
        ToolRouteKind.UNKNOWN -> R.string.tools_route_unknown
        ToolRouteKind.WIREGUARD -> R.string.tools_route_wireguard
        ToolRouteKind.LOCAL -> R.string.tools_route_local
        ToolRouteKind.MULLVAD -> R.string.tools_route_mullvad
        ToolRouteKind.DIRECT -> R.string.tools_route_direct
        ToolRouteKind.BLOCKED -> R.string.tools_route_blocked
        ToolRouteKind.MULLVAD_DNS -> R.string.tools_route_mullvad_dns
        ToolRouteKind.SYSTEM_DNS -> R.string.tools_route_system_dns
    }

internal data class ToolRouteDisplay(
    val route: ToolRoute,
    val dnsServer: String? = null,
    val dns: Boolean = false,
    val family: Boolean? = null,
)

@Composable
internal fun ToolRouteSection(routes: List<ToolRouteDisplay>, finding: Boolean) {
    Column(
        verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    ) {
        SectionHeading(stringResource(R.string.tools_route_heading))
        ListGroup {
            if (routes.isEmpty()) {
                ToolValueRow(
                    stringResource(
                        if (finding) R.string.tools_route_finding else R.string.tools_route_idle
                    )
                )
            }
            routes.forEach { entry ->
                ToolRouteRow(entry)
                if (entry.dns) {
                    val missing =
                        if (entry.route.kind == ToolRouteKind.BLOCKED)
                            R.string.tools_dns_server_blocked
                        else R.string.tools_dns_server_unknown
                    ToolValueRow(
                        stringResource(R.string.tools_dns_server),
                        entry.dnsServer ?: stringResource(missing),
                        selectable = entry.dnsServer != null,
                    )
                }
            }
        }
    }
}

@Composable
private fun ToolRouteRow(entry: ToolRouteDisplay) {
    val route = entry.route
    val blocked = route.kind == ToolRouteKind.BLOCKED
    MullvadListItem(
        position = Position.Middle,
        leadingContent = {
            Icon(
                toolRouteIcon(route.kind),
                contentDescription = null,
                modifier = Modifier.padding(end = Dimens.smallPadding),
                tint =
                    if (blocked) MaterialTheme.colorScheme.error
                    else MaterialTheme.colorScheme.positive,
            )
        },
    ) {
        Column(Modifier.padding(vertical = Dimens.smallPadding, horizontal = Dimens.tinyPadding)) {
            Text(
                stringResource(formatToolRoute(route)),
                style = MaterialTheme.typography.bodyLarge,
                fontWeight = FontWeight.Bold,
            )
            entry.family?.let {
                RouteDetail(
                    stringResource(if (it) R.string.tools_dns_aaaa else R.string.tools_dns_a)
                )
            }
            route.range?.let { RouteDetail(stringResource(R.string.tools_route_range, it)) }
            route.rule?.let { RouteDetail(stringResource(R.string.tools_route_rule, it)) }
            if (route.blockReason != ToolBlockReason.SPLIT_DNS_UNAVAILABLE) {
                route.suffix?.let {
                    RouteDetail(stringResource(R.string.tools_route_suffix, it.removeSuffix(".")))
                }
            }
            route.relay?.let {
                RouteDetail(
                    stringResource(
                        if (route.kind == ToolRouteKind.WIREGUARD) R.string.tools_route_via
                        else R.string.tools_route_relay,
                        it,
                    )
                )
            }
            if (blocked) BlockDetail(route)
            else if (route.kind == ToolRouteKind.UNKNOWN)
                RouteDetail(stringResource(R.string.tools_route_unknown_detail))
            else PhysicalDetail(route)
        }
    }
}

internal fun toolRouteIcon(kind: ToolRouteKind) =
    when (kind) {
        ToolRouteKind.BLOCKED -> Icons.Rounded.Block
        ToolRouteKind.WIREGUARD,
        ToolRouteKind.MULLVAD,
        ToolRouteKind.MULLVAD_DNS -> Icons.Rounded.VpnKey
        ToolRouteKind.LOCAL -> Icons.Rounded.Wifi
        ToolRouteKind.DIRECT,
        ToolRouteKind.SYSTEM_DNS -> Icons.Rounded.Language
        ToolRouteKind.UNKNOWN -> Icons.Rounded.DeviceHub
    }

@Composable
private fun BlockDetail(route: ToolRoute) {
    val detail =
        when (route.blockReason) {
            ToolBlockReason.UNSPECIFIED -> return
            ToolBlockReason.SPLIT_DNS_UNAVAILABLE -> {
                RouteDetail(
                    stringResource(
                        R.string.tools_block_split_dns,
                        route.suffix.orEmpty().removeSuffix("."),
                    ),
                    error = true,
                )
                return
            }
            ToolBlockReason.KILL_SWITCH -> R.string.tools_block_kill_switch
            ToolBlockReason.WAITING_FOR_MULLVAD -> R.string.tools_block_waiting
            ToolBlockReason.WIREGUARD_OFF -> R.string.tools_block_wireguard_off
            ToolBlockReason.WIREGUARD_UNAVAILABLE -> R.string.tools_block_wireguard_unavailable
            ToolBlockReason.NOT_IN_ALLOWED_IPS -> R.string.tools_block_not_in_allowed_ips
            ToolBlockReason.LOCAL_ICMP_UNSUPPORTED -> R.string.tools_block_local_icmp
            ToolBlockReason.MULLVAD_CONNECTING -> R.string.tools_block_mullvad_connecting
            ToolBlockReason.MULLVAD_BLOCKED -> R.string.tools_block_mullvad_blocked
            ToolBlockReason.PRIVATE_DNS -> R.string.tools_block_private_dns
        }
    RouteDetail(stringResource(detail), error = true)
}

@Composable
private fun PhysicalDetail(route: ToolRoute) {
    val name = route.interfaceName
    val detail =
        if (name == null) stringResource(R.string.tools_route_interface_missing)
        else
            when (route.transport) {
                "wifi" ->
                    stringResource(
                        R.string.tools_route_wifi,
                        route.wifiName?.let { "$it ($name)" } ?: name,
                    )
                "cellular" -> stringResource(R.string.tools_route_cellular, name)
                "ethernet" -> stringResource(R.string.tools_route_ethernet, name)
                else -> name
            }
    RouteDetail(detail)
}

@Composable
internal fun RouteDetail(text: String, error: Boolean = false) {
    Text(
        text,
        style = MaterialTheme.typography.bodyMedium,
        color =
            if (error) MaterialTheme.colorScheme.error
            else MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
internal fun ToolValueRow(label: String, value: String? = null, selectable: Boolean = false) {
    MullvadListItem(position = Position.Middle) {
        Column(
            modifier =
                Modifier.padding(vertical = Dimens.smallPadding, horizontal = Dimens.tinyPadding),
            verticalArrangement = Arrangement.spacedBy(Dimens.tinyPadding),
        ) {
            Text(
                label,
                style = MaterialTheme.typography.bodyLarge,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
            )
            if (value != null) {
                if (selectable) SelectionContainer { ToolAddress(value) } else RouteDetail(value)
            }
        }
    }
}

@Composable
internal fun ToolAddress(value: String) {
    Text(value, style = MaterialTheme.typography.bodyMedium.copy(textDirection = TextDirection.Ltr))
}
