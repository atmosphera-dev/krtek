package net.mullvad.mullvadvpn.feature.lansharing.impl

import android.os.Parcelable
import java.util.UUID
import kotlinx.parcelize.Parcelize
import net.mullvad.mullvadvpn.lib.model.HomeDnsResolver
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.HomeTunnelDnsAssociation
import net.mullvad.mullvadvpn.lib.model.LocalBypassRule
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.SplitDnsDomain
import net.mullvad.mullvadvpn.lib.model.SplitDnsPolicy

/** Stable row identity prevents a removal from transferring field focus to another domain. */
@Parcelize
data class SplitDnsDomainDraft(val id: String, val text: String) : Parcelable {
    fun canonical(): String? = SplitDnsDomain.normalize(text)

    fun preview(): String? = canonical()?.removeSuffix(".")

    override fun toString(): String = "SplitDnsDomainDraft(redacted)"

    companion object {
        fun from(value: String): SplitDnsDomainDraft =
            SplitDnsDomainDraft(
                UUID.randomUUID().toString(),
                // Invalid represented values remain exact and repairable. Only
                // already canonical values lose the root dot for presentation.
                if (SplitDnsDomain.normalize(value) == value) value.removeSuffix(".") else value,
            )
    }
}

/** Presentation only: no preference store, network lookup or Local-rule mutation. */
@Parcelize
data class SplitDnsDraft(
    val enabled: Boolean = false,
    val domains: List<SplitDnsDomainDraft> = emptyList(),
    val homeResolver: String = "",
    val localRuleId: String? = null,
    val viaHomeTunnel: Boolean = false,
    val homeTunnelId: String? = null,
) : Parcelable {
    fun policy(
        rules: List<LocalBypassRule>,
        homeTunnels: List<HomeTunnel> = emptyList(),
    ): SplitDnsPolicy? {
        val suffixes = domains.map { it.canonical() }
        val resolver = HomeDnsResolver.parse(homeResolver)
        val association = localRuleId?.let { runCatching { UUID.fromString(it) }.getOrNull() }
        val profileId = homeTunnelId?.let { runCatching { UUID.fromString(it) }.getOrNull() }
        val invalidAssociation =
            (localRuleId != null && association == null) ||
                (homeTunnelId != null && profileId == null)
        val invalid =
            suffixes.any { it == null } ||
                (homeResolver.isNotEmpty() && resolver == null) ||
                invalidAssociation
        if (invalid) return null
        return SplitDnsPolicy(
                enabled,
                suffixes.filterNotNull().distinct(),
                resolver,
                association,
                if (viaHomeTunnel) HomeTunnelDnsAssociation(profileId) else null,
            )
            .takeIf { it.validationError(rules, homeTunnels) == null }
    }

    fun replacement(current: LocalNetworkAccess): LocalNetworkAccess? =
        policy(current.rules, current.homeTunnels)?.let { split ->
            current.copy(splitDns = split).takeIf { it.validationError() == null }
        }

    fun selectHomeTunnel(profileId: UUID?): SplitDnsDraft =
        copy(viaHomeTunnel = true, homeTunnelId = profileId?.toString(), localRuleId = null)

    fun selectLocal(): SplitDnsDraft = copy(viaHomeTunnel = false, homeTunnelId = null)

    /** The first field the user must fix, in the order the editor shows them. */
    fun problem(current: LocalNetworkAccess): Int? {
        val resolver = HomeDnsResolver.parse(homeResolver)
        return when {
            domains.any { it.canonical() == null } -> R.string.split_dns_invalid_domain
            homeResolver.isNotEmpty() && resolver == null -> R.string.split_dns_invalid_home_ip
            !enabled -> null
            domains.isEmpty() -> R.string.split_dns_missing_domain
            resolver == null -> R.string.split_dns_invalid_home_ip
            viaHomeTunnel -> homeTunnelProblem(current.homeTunnels)
            else -> localRuleProblem(current.rules, resolver)
        }
    }

    private fun localRuleProblem(rules: List<LocalBypassRule>, resolver: HomeDnsResolver): Int? {
        val association = localRuleId?.let { id -> rules.find { it.id.toString() == id } }
        return when {
            association == null -> R.string.split_dns_missing_home_network
            association.cidrs.none { it.contains(resolver.addressBytes()) } ->
                R.string.split_dns_home_ip_not_covered
            else -> null
        }
    }

    private fun homeTunnelProblem(homeTunnels: List<HomeTunnel>): Int? =
        when {
            localRuleId != null -> R.string.split_dns_conflicting_paths
            homeTunnels.none { it.id.toString() == homeTunnelId } ->
                R.string.split_dns_missing_home_tunnel
            else -> null
        }

    /** Row identities are presentation only; saved values decide whether two drafts differ. */
    fun sameContent(other: SplitDnsDraft): Boolean =
        copy(domains = domains.map { it.copy(id = "") }) ==
            other.copy(domains = other.domains.map { it.copy(id = "") })

    override fun toString(): String = "SplitDnsDraft(redacted)"

    companion object {
        fun from(policy: SplitDnsPolicy): SplitDnsDraft =
            SplitDnsDraft(
                policy.enabled,
                policy.suffixes.map(SplitDnsDomainDraft::from),
                policy.homeResolver?.numericAddress.orEmpty(),
                policy.localRuleId?.toString(),
                policy.homeTunnel != null,
                policy.homeTunnel?.profileId?.toString(),
            )
    }
}

@Parcelize
data class SplitDnsEditorState(
    val draft: SplitDnsDraft? = null,
    val baseline: SplitDnsDraft? = null,
    val confirmDiscard: Boolean = false,
) : Parcelable {
    val dirty: Boolean
        get() = draft != null && draft != baseline

    fun requestClose(): SplitDnsEditorState =
        if (dirty) copy(confirmDiscard = true) else SplitDnsEditorState()

    override fun toString(): String = "SplitDnsEditorState(dirty=$dirty)"
}
