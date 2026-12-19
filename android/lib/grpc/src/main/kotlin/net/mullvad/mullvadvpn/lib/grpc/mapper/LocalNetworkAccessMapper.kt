package net.mullvad.mullvadvpn.lib.grpc.mapper

import java.util.UUID
import mullvad_daemon.management_interface.LocalBypassRule
import mullvad_daemon.management_interface.LocalNetworkAccess
import mullvad_daemon.management_interface.SplitDnsPathMode as WireSplitDnsPathMode
import mullvad_daemon.management_interface.SplitDnsPolicy as WireSplitDnsPolicy
import mullvad_daemon.management_interface.TunnelDnsAssociation
import net.mullvad.mullvadvpn.lib.model.HomeDnsResolver
import net.mullvad.mullvadvpn.lib.model.HomeTunnelDnsAssociation
import net.mullvad.mullvadvpn.lib.model.LocalBypassRule as ModelLocalBypassRule
import net.mullvad.mullvadvpn.lib.model.LocalCidr
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess as ModelLocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.SplitDnsPathMode
import net.mullvad.mullvadvpn.lib.model.SplitDnsPolicy
import net.mullvad.mullvadvpn.lib.model.SsidIdentity
import okio.ByteString.Companion.toByteString

internal fun LocalNetworkAccess.toDomain(): ModelLocalNetworkAccess {
    // Reads preserve stored values, including semantic errors, for the editor.
    // Only mutation serialization validates and normalizes policy.
    return ModelLocalNetworkAccess(
        enabled = enabled,
        rules = rules.map(LocalBypassRule::toLocalBypassRule),
        skipLocalRulesForExcludedApps = skip_local_rules_for_excluded_apps ?: true,
        splitDns = split_dns?.toSplitDnsPolicy() ?: SplitDnsPolicy(),
        homeTunnels = home_tunnels.map { it.toDomainHomeTunnel() },
        supportsSplitDnsPathModes = supports_split_dns_path_modes,
    )
}

private fun WireSplitDnsPolicy.toSplitDnsPolicy(): SplitDnsPolicy =
    SplitDnsPolicy(
        enabled = enabled,
        suffixes = suffixes,
        homeResolver =
            home_resolver?.let {
                HomeDnsResolver.parse(it)
                    ?: throw IllegalArgumentException("Invalid Home resolver address")
            },
        localRuleId = local_rule_id?.let(::localRuleId),
        homeTunnel = home_tunnel?.let { HomeTunnelDnsAssociation(it.profile_id?.let(::homeId)) },
        pathMode = path_mode?.toSplitDnsPathMode(),
    )

internal fun SplitDnsPolicy.toWireSplitDnsPolicy(): WireSplitDnsPolicy =
    WireSplitDnsPolicy(
        enabled = enabled,
        suffixes = suffixes,
        home_resolver = homeResolver?.numericAddress,
        local_rule_id = localRuleId?.toString(),
        home_tunnel = homeTunnel?.let { TunnelDnsAssociation(it.profileId?.toString()) },
        path_mode = pathMode?.toWire(),
    )

private fun WireSplitDnsPathMode.toSplitDnsPathMode() =
    when (this) {
        WireSplitDnsPathMode.SPLIT_DNS_PATH_MODE_LOCAL -> SplitDnsPathMode.Local
        WireSplitDnsPathMode.SPLIT_DNS_PATH_MODE_TUNNEL -> SplitDnsPathMode.Tunnel
        WireSplitDnsPathMode.SPLIT_DNS_PATH_MODE_AUTOMATIC -> SplitDnsPathMode.Automatic
    }

private fun SplitDnsPathMode.toWire() =
    when (this) {
        SplitDnsPathMode.Local -> WireSplitDnsPathMode.SPLIT_DNS_PATH_MODE_LOCAL
        SplitDnsPathMode.Tunnel -> WireSplitDnsPathMode.SPLIT_DNS_PATH_MODE_TUNNEL
        SplitDnsPathMode.Automatic -> WireSplitDnsPathMode.SPLIT_DNS_PATH_MODE_AUTOMATIC
    }

private fun LocalBypassRule.toLocalBypassRule(): ModelLocalBypassRule {
    return ModelLocalBypassRule(
        id = localRuleId(id),
        name = name,
        enabled = enabled,
        cidrs =
            cidrs.map {
                LocalCidr.parse(it).getOrNull()
                    ?: throw IllegalArgumentException("Invalid local prefix")
            },
        ssidIds =
            ssid_ids.map {
                SsidIdentity.fromBytes(it.toByteArray())
                    ?: throw IllegalArgumentException("Invalid SSID byte identity")
            },
    )
}

internal fun localRuleId(text: String): UUID {
    return fullUuid(text, "Invalid local rule identifier")
}

internal fun homeId(text: String): UUID = fullUuid(text, "Invalid Home identifier")

private fun fullUuid(text: String, message: String): UUID {
    val uuid =
        try {
            UUID.fromString(text)
        } catch (_: IllegalArgumentException) {
            throw IllegalArgumentException(message)
        }
    // UUID.fromString also accepts abbreviated groups; require the full wire form.
    require(uuid.toString().equals(text, ignoreCase = true)) { message }
    return uuid
}

internal fun ModelLocalNetworkAccess.fromDomain(): LocalNetworkAccess {
    require(validationError() == null) { "Invalid local network policy" }
    return asExpected()
}

/** A read snapshot is an exact comparison token, never replacement input. */
internal fun ModelLocalNetworkAccess.asExpected(): LocalNetworkAccess {
    return LocalNetworkAccess(
        enabled = enabled,
        skip_local_rules_for_excluded_apps = skipLocalRulesForExcludedApps,
        split_dns = splitDns.takeUnless { it == SplitDnsPolicy() }?.toWireSplitDnsPolicy(),
        home_tunnels = homeTunnels.map { it.toWireHomeTunnel() },
        rules =
            rules.map { rule ->
                LocalBypassRule(
                    id = rule.id.toString(),
                    name = rule.name,
                    enabled = rule.enabled,
                    cidrs = rule.cidrs.map { it.toString() },
                    ssid_ids = rule.ssidIds.map { it.bytes().toByteString() },
                )
            },
    )
}
