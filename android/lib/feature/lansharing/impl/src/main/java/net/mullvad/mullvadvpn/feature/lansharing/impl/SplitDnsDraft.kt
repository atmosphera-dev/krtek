package net.mullvad.mullvadvpn.feature.lansharing.impl

import android.os.Parcelable
import java.util.UUID
import kotlinx.parcelize.Parcelize
import net.mullvad.mullvadvpn.lib.model.HomeDnsResolver
import net.mullvad.mullvadvpn.lib.model.HomeImportPreview
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.HomeTunnelDnsAssociation
import net.mullvad.mullvadvpn.lib.model.LocalBypassRule
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.SplitDnsDomain
import net.mullvad.mullvadvpn.lib.model.SplitDnsPathMode
import net.mullvad.mullvadvpn.lib.model.SplitDnsPolicy

/** Stable row identity prevents a removal from transferring field focus to another domain. */
@Parcelize
data class SplitDnsDomainDraft(val id: String, val text: String) : Parcelable {
    fun canonical(): String? = SplitDnsDomain.normalize(text)

    fun preview(): String? = canonical()?.removeSuffix(".")

    override fun toString(): String = "SplitDnsDomainDraft(redacted)"

    companion object {
        fun from(value: String): SplitDnsDomainDraft =
            SplitDnsDomainDraft(UUID.randomUUID().toString(), splitDnsDomainDisplay(value))
    }
}

// Invalid represented values remain exact and repairable. Only already canonical
// values lose the root dot for presentation.
internal fun splitDnsDomainDisplay(value: String): String =
    if (SplitDnsDomain.normalize(value) == value) value.removeSuffix(".") else value

/** Presentation only: no preference store, network lookup or Local-rule mutation. */
@Parcelize
data class SplitDnsDraft(
    val enabled: Boolean = false,
    val domains: List<SplitDnsDomainDraft> = emptyList(),
    val homeResolver: String = "",
    val localRuleId: String? = null,
    val path: SplitDnsPathMode = SplitDnsPathMode.Local,
    val homeTunnelId: String? = null,
    val explicitPathMode: Boolean = false,
    val explicitLocalRule: Boolean = false,
    val importedResolver: Boolean = false,
    val hasMismatchedTunnel: Boolean = false,
) : Parcelable {
    fun policy(
        rules: List<LocalBypassRule>,
        homeTunnels: List<HomeTunnel> = emptyList(),
    ): SplitDnsPolicy? {
        val tunnel = homeTunnels.singleOrNull()?.let(SplitDnsTunnel::from)
        if (problem(rules, tunnel) != null) return null
        val association =
            if (path.usesTunnel || hasMismatchedTunnel) {
                HomeTunnelDnsAssociation(homeTunnelId?.let(UUID::fromString))
            } else null
        return policyInput(rules, association).takeIf {
            it.validationError(rules, homeTunnels) == null
        }
    }

    internal fun inlinePolicy(
        rules: List<LocalBypassRule>,
        tunnel: SplitDnsTunnel,
    ): SplitDnsPolicy? = takeIf {
        enabled && path.usesTunnel && problem(rules, tunnel, pending = true) == null
    }
        ?.policyInput(rules, HomeTunnelDnsAssociation(null))

    private fun policyInput(
        rules: List<LocalBypassRule>,
        association: HomeTunnelDnsAssociation?,
    ): SplitDnsPolicy =
        SplitDnsPolicy(
            enabled = enabled,
            suffixes = domainValues().mapNotNull { it.canonical() },
            homeResolver = HomeDnsResolver.parse(homeResolver),
            localRuleId = selectedLocalRuleId(rules)?.let(UUID::fromString),
            homeTunnel = association,
            pathMode = path.takeIf { explicitPathMode },
        )

    fun replacement(current: LocalNetworkAccess): LocalNetworkAccess? =
        policy(current.rules, current.homeTunnels)?.let { split ->
            current.copy(splitDns = split).takeIf { it.validationError() == null }
        }

    fun selectPath(mode: SplitDnsPathMode, profileId: String?, explicit: Boolean): SplitDnsDraft =
        copy(
            path = mode,
            explicitPathMode = explicit,
            homeTunnelId = profileId.takeIf { mode.usesTunnel },
            localRuleId = localRuleId.takeIf { mode.usesLocal },
            explicitLocalRule = explicitLocalRule && mode.usesLocal,
            hasMismatchedTunnel = false,
        )

    internal fun needsPathSelection(tunnel: SplitDnsTunnel?): Boolean =
        hasMismatchedTunnel ||
            (!path.usesLocal && localRuleId != null) ||
            (path.usesTunnel && (tunnel == null || tunnel.id != homeTunnelId))

    internal fun selectedLocalRuleId(rules: List<LocalBypassRule>): String? {
        if (!path.usesLocal || explicitLocalRule) return localRuleId
        val matching = matchingLocalRulesForResolver(rules, HomeDnsResolver.parse(homeResolver))
        return localRuleId?.takeIf { id -> matching.any { it.id.toString() == id } }
            ?: matching.singleOrNull()?.id?.toString()
    }

    /** The first field the user must fix, in the order the editor shows them. */
    fun problem(current: LocalNetworkAccess): Int? =
        problem(current.rules, current.homeTunnels.singleOrNull()?.let(SplitDnsTunnel::from))

    internal fun problem(
        rules: List<LocalBypassRule>,
        tunnel: SplitDnsTunnel?,
        pending: Boolean = false,
    ): Int? {
        val resolver = HomeDnsResolver.parse(homeResolver)
        val suffixes = domainValues().map { it.canonical() }
        val selected = selectedLocalRuleId(rules)
        val invalidIds =
            listOfNotNull(selected, homeTunnelId.takeUnless { pending }).any { id ->
                runCatching { UUID.fromString(id) }.isFailure
            }
        return when {
            suffixes.any { it == null } -> R.string.split_dns_invalid_domain
            suffixes.distinct().size != suffixes.size -> R.string.split_dns_duplicate_domain
            homeResolver.isNotEmpty() && resolver == null -> R.string.split_dns_invalid_home_ip
            invalidIds -> R.string.split_dns_invalid
            !enabled -> null
            suffixes.isEmpty() -> R.string.split_dns_missing_domain
            resolver == null -> R.string.split_dns_invalid_home_ip
            else -> pathProblem(rules, tunnel, resolver, selected)
        }
    }

    private fun pathProblem(
        rules: List<LocalBypassRule>,
        tunnel: SplitDnsTunnel?,
        resolver: HomeDnsResolver,
        selected: String?,
    ): Int? =
        when {
            (!path.usesLocal && selected != null) || hasMismatchedTunnel ->
                R.string.split_dns_conflicting_paths
            path.usesTunnel && (tunnel == null || tunnel.id != homeTunnelId) ->
                R.string.split_dns_missing_home_tunnel
            path.usesTunnel && tunnel?.canReach(resolver) != true ->
                R.string.split_dns_tunnel_ip_not_covered
            path.usesLocal -> localRuleProblem(rules, resolver, selected)
            else -> null
        }

    private fun domainValues(): List<SplitDnsDomainDraft> = domains.filter { it.text.isNotEmpty() }

    /** Row identities are presentation only; saved values decide whether two drafts differ. */
    fun sameContent(other: SplitDnsDraft): Boolean = comparable() == other.comparable()

    private fun comparable() =
        copy(
            domains = domainValues().map { it.copy(id = "") },
            importedResolver = false,
        )

    override fun toString(): String = "SplitDnsDraft(redacted)"

    companion object {
        fun from(policy: SplitDnsPolicy): SplitDnsDraft =
            SplitDnsDraft(
                policy.enabled,
                policy.suffixes.map(SplitDnsDomainDraft::from),
                policy.homeResolver?.numericAddress.orEmpty(),
                policy.localRuleId?.toString(),
                policy.pathMode
                    ?: if (policy.homeTunnel == null) SplitDnsPathMode.Local
                    else SplitDnsPathMode.Tunnel,
                policy.homeTunnel?.profileId?.toString(),
                explicitPathMode = policy.pathMode != null,
                explicitLocalRule = policy.localRuleId != null,
                hasMismatchedTunnel =
                    policy.pathMode == SplitDnsPathMode.Local && policy.homeTunnel != null,
            )
    }
}

internal data class SplitDnsTunnel(
    val id: String,
    val enabled: Boolean,
    val dnsServers: List<String>,
    val addresses: List<String>,
    val allowedIps: List<String>,
) {
    fun canReach(resolver: HomeDnsResolver): Boolean =
        resolver.isUsableThrough(allowedIps, addresses)

    companion object {
        fun from(tunnel: HomeTunnel) =
            SplitDnsTunnel(
                tunnel.id.toString(),
                tunnel.enabled,
                tunnel.network.dnsServers,
                tunnel.network.addresses,
                tunnel.peer.allowedIps,
            )

        fun from(preview: HomeImportPreview) =
            SplitDnsTunnel(
                preview.draft.id,
                false,
                preview.network.dnsServers,
                preview.network.addresses,
                preview.peer.allowedIps,
            )
    }
}

internal fun matchingLocalRulesForResolver(
    rules: List<LocalBypassRule>,
    resolver: HomeDnsResolver?,
): List<LocalBypassRule> {
    if (resolver == null) return rules.takeIf { it.size == 1 }.orEmpty()
    val address = resolver.addressBytes()
    return rules.filter { rule -> rule.cidrs.any { it.contains(address) } }
}

private fun localRuleProblem(
    rules: List<LocalBypassRule>,
    resolver: HomeDnsResolver,
    selected: String?,
): Int? {
    val matches = matchingLocalRulesForResolver(rules, resolver)
    return when {
        matches.isEmpty() -> R.string.split_dns_home_ip_not_covered
        selected == null -> R.string.split_dns_missing_home_network
        matches.none { it.id.toString() == selected } -> R.string.split_dns_home_ip_not_covered
        else -> null
    }
}

internal fun splitDnsPaths(hasTunnel: Boolean, hasLocal: Boolean, importing: Boolean = false) =
    buildList {
        if (hasTunnel && hasLocal) add(SplitDnsPathMode.Automatic)
        if (hasTunnel) add(SplitDnsPathMode.Tunnel)
        if (hasLocal && !importing) add(SplitDnsPathMode.Local)
    }

internal fun initialSplitDnsDraft(policy: LocalNetworkAccess): SplitDnsDraft =
    initialSplitDnsDraft(policy, policy.homeTunnels.singleOrNull()?.let(SplitDnsTunnel::from))

internal fun initialSplitDnsDraft(
    policy: LocalNetworkAccess,
    tunnel: SplitDnsTunnel?,
): SplitDnsDraft {
    val mode =
        when {
            tunnel == null -> SplitDnsPathMode.Local
            policy.rules.isEmpty() -> SplitDnsPathMode.Tunnel
            else -> SplitDnsPathMode.Automatic
        }
    val tunnelResolvers =
        tunnel?.dnsServers.orEmpty().mapNotNull(HomeDnsResolver::parse).filter {
            tunnel?.canReach(it) == true
        }
    val preferred =
        tunnelResolvers.firstOrNull {
            mode == SplitDnsPathMode.Automatic &&
                matchingLocalRulesForResolver(policy.rules, it).isNotEmpty()
        } ?: tunnelResolvers.firstOrNull()
    return SplitDnsDraft(
        enabled = tunnel != null || policy.rules.isNotEmpty(),
        homeResolver = preferred?.numericAddress.orEmpty(),
        path = mode,
        localRuleId =
            matchingLocalRulesForResolver(policy.rules, preferred)
                .singleOrNull()
                ?.id
                ?.toString()
                .takeIf { mode.usesLocal },
        homeTunnelId = tunnel?.id,
        explicitPathMode = policy.supportsSplitDnsPathModes || mode == SplitDnsPathMode.Automatic,
        importedResolver = preferred != null,
    )
}

@Parcelize
data class SplitDnsEditorState(
    val draft: SplitDnsDraft? = null,
    val baseline: SplitDnsDraft? = null,
    val confirmDiscard: Boolean = false,
    val fresh: Boolean = false,
    val stagedLocalRule: LocalRuleDraft? = null,
) : Parcelable {
    val dirty: Boolean
        get() =
            draft != null &&
                (stagedLocalRule != null || baseline == null || !draft.sameContent(baseline))

    /** The candidate is used for editor validation only; the daemon CAS uses the saved policy. */
    internal fun policyWithStagedRule(saved: LocalNetworkAccess): LocalNetworkAccess? {
        val staged = stagedLocalRule ?: return saved
        return staged.rule()?.let { LocalRuleMutations.save(saved, original = null, rule = it) }
    }

    fun requestClose(): SplitDnsEditorState =
        if (dirty) copy(confirmDiscard = true) else SplitDnsEditorState()

    override fun toString(): String = "SplitDnsEditorState(dirty=$dirty)"
}
