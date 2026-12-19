package net.mullvad.mullvadvpn.lib.model

import java.util.UUID

/** Raw representable drafts stay lossless until an accepted atomic replacement. */
data class SplitDnsPolicy(
    val enabled: Boolean = false,
    val suffixes: List<String> = emptyList(),
    val homeResolver: HomeDnsResolver? = null,
    val localRuleId: UUID? = null,
    val homeTunnel: HomeTunnelDnsAssociation? = null,
    val pathMode: SplitDnsPathMode? = null,
) {
    fun effectivePathMode(): SplitDnsPathMode? {
        val mode =
            pathMode ?: if (homeTunnel == null) SplitDnsPathMode.Local else SplitDnsPathMode.Tunnel
        return mode.takeUnless {
            (!it.usesLocal && localRuleId != null) || (!it.usesTunnel && homeTunnel != null)
        }
    }

    fun validationError(
        rules: List<LocalBypassRule>,
        homeTunnels: List<HomeTunnel> = emptyList(),
    ): SplitDnsPolicyError? {
        val resolver = homeResolver
        val mode = effectivePathMode()
        return when {
            suffixes.any { SplitDnsDomain.normalize(it) == null } ->
                SplitDnsPolicyError.InvalidDomain
            mode == null -> SplitDnsPolicyError.ConflictingAssociations
            !enabled -> null
            suffixes.isEmpty() -> SplitDnsPolicyError.MissingSuffix
            resolver == null -> SplitDnsPolicyError.MissingResolver
            else -> pathError(mode, resolver, rules, homeTunnels)
        }
    }

    private fun pathError(
        mode: SplitDnsPathMode,
        resolver: HomeDnsResolver,
        rules: List<LocalBypassRule>,
        tunnels: List<HomeTunnel>,
    ): SplitDnsPolicyError? {
        val localError = if (mode.usesLocal) localAssociationError(rules, resolver) else null
        return localError
            ?: if (mode.usesTunnel) tunnelAssociationError(tunnels, resolver) else null
    }

    private fun tunnelAssociationError(
        tunnels: List<HomeTunnel>,
        resolver: HomeDnsResolver,
    ): SplitDnsPolicyError? {
        val id = homeTunnel?.profileId ?: return SplitDnsPolicyError.MissingAssociation
        val tunnel = tunnels.find { it.id == id }
        return when {
            tunnel == null -> SplitDnsPolicyError.UnknownAssociation
            !resolver.isUsableThrough(tunnel.peer.allowedIps, tunnel.network.addresses) ->
                SplitDnsPolicyError.UnusableTunnelResolver
            else -> null
        }
    }

    private fun localAssociationError(
        rules: List<LocalBypassRule>,
        resolver: HomeDnsResolver,
    ): SplitDnsPolicyError? {
        val id = localRuleId ?: return SplitDnsPolicyError.MissingAssociation
        val rule = rules.find { it.id == id }
        // Saving DNS never enables the Local master/rule or changes its coverage.
        return when {
            rule == null -> SplitDnsPolicyError.UnknownAssociation
            rule.cidrs.none { it.contains(resolver.addressBytes()) } ->
                SplitDnsPolicyError.ResolverNotCovered
            else -> null
        }
    }

    override fun toString(): String =
        "SplitDnsPolicy(enabled=$enabled suffix-count=${suffixes.size} " +
            "has-resolver=${homeResolver != null} has-association=${localRuleId != null})"
}

enum class SplitDnsPathMode(val usesLocal: Boolean, val usesTunnel: Boolean) {
    Local(usesLocal = true, usesTunnel = false),
    Tunnel(usesLocal = false, usesTunnel = true),
    Automatic(usesLocal = true, usesTunnel = true),
}

enum class SplitDnsPolicyError {
    InvalidDomain,
    MissingSuffix,
    MissingResolver,
    MissingAssociation,
    UnknownAssociation,
    ConflictingAssociations,
    ResolverNotCovered,
    UnusableTunnelResolver,
}
