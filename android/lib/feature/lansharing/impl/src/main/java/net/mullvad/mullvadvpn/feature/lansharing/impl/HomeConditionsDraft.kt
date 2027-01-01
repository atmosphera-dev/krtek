package net.mullvad.mullvadvpn.feature.lansharing.impl

import java.util.UUID
import net.mullvad.mullvadvpn.lib.model.GroupNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionGroup
import net.mullvad.mullvadvpn.lib.model.HomeConditionMode
import net.mullvad.mullvadvpn.lib.model.HomeConditionNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionTransport
import net.mullvad.mullvadvpn.lib.model.HomeConditions
import net.mullvad.mullvadvpn.lib.model.LocalCidr
import net.mullvad.mullvadvpn.lib.model.MAX_CONDITION_GROUPS
import net.mullvad.mullvadvpn.lib.model.normalizeIpv4Cidr

/** What a group can ask of the network. */
enum class GroupNetworkChoice {
    Any,
    AnyWifi,
    Wifi,
    Ethernet,
}

/**
 * A group as it is typed. A Wi-Fi name stays while another network is chosen, so that choosing
 * [GroupNetworkChoice.Wifi] again brings it back. It is only saved with that choice.
 */
data class ConditionGroupDraft(
    val id: String = UUID.randomUUID().toString(),
    val network: GroupNetworkChoice = GroupNetworkChoice.Any,
    val wifiName: LocalWifiDraft = LocalWifiDraft(""),
    val range: String = "",
) {
    /** The canonical range, or null for text that is none. */
    private val cidr: String?
        get() = normalizeIpv4Cidr(range)

    val wifiNameProblem: Int?
        get() =
            R.string.home_conditions_invalid_ssid.takeIf {
                network == GroupNetworkChoice.Wifi && wifiName.identity() == null
            }

    val rangeProblem: Int?
        get() =
            when {
                range.isBlank() ->
                    R.string.home_conditions_incomplete.takeIf { network == GroupNetworkChoice.Any }
                cidr == null -> R.string.home_conditions_invalid_cidr
                else -> null
            }

    val problem: Int?
        get() = wifiNameProblem ?: rangeProblem

    /** The group to save, or null if something has to be corrected first. */
    val group: HomeConditionGroup?
        get() {
            if (problem != null) return null
            val saved =
                when (network) {
                    GroupNetworkChoice.Any -> GroupNetwork.Any
                    GroupNetworkChoice.AnyWifi -> GroupNetwork.AnyWifi
                    GroupNetworkChoice.Wifi -> wifiName.identity()?.let { GroupNetwork.Wifi(it) }
                    GroupNetworkChoice.Ethernet -> GroupNetwork.Ethernet
                }
            return saved?.let { HomeConditionGroup(it, cidr) }
        }

    /** What saving would store. As long as that is nothing, what is typed. */
    internal val content: Any
        get() = group ?: copy(id = "")

    internal val isUntouched: Boolean
        get() = content == ConditionGroupDraft(id = "")

    /** A name that can't be typed keeps its bytes until the text is another one. */
    fun withWifiName(text: String): ConditionGroupDraft =
        if (text == wifiName.text) this else copy(wifiName = LocalWifiDraft(text))

    override fun toString(): String = "ConditionGroupDraft(redacted)"

    companion object {
        fun from(group: HomeConditionGroup): ConditionGroupDraft {
            val network = group.network
            return ConditionGroupDraft(
                network =
                    when (network) {
                        GroupNetwork.Any -> GroupNetworkChoice.Any
                        GroupNetwork.AnyWifi -> GroupNetworkChoice.AnyWifi
                        is GroupNetwork.Wifi -> GroupNetworkChoice.Wifi
                        GroupNetwork.Ethernet -> GroupNetworkChoice.Ethernet
                    },
                wifiName =
                    if (network is GroupNetwork.Wifi) LocalWifiDraft.from(network.ssid)
                    else LocalWifiDraft(""),
                range = group.cidr.orEmpty(),
            )
        }
    }
}

data class HomeConditionsDraft(
    val enabled: Boolean = false,
    val mode: HomeConditionMode = HomeConditionMode.PauseOnMatch,
    val groups: List<ConditionGroupDraft> = emptyList(),
) {
    /** The first problem from the top. */
    val saveProblem: Int?
        get() =
            groups.indices.firstNotNullOfOrNull { index ->
                groups[index].problem
                    ?: R.string.home_conditions_duplicate.takeIf { isRepeated(index) }
            } ?: R.string.home_conditions_add_condition.takeIf { enabled && groups.isEmpty() }

    /**
     * The conditions to save, or null if something has to be corrected first. Without the old form
     * of the groups, so that saving no group removes them instead of keeping the saved ones.
     */
    val conditions: HomeConditions?
        get() =
            if (saveProblem == null) HomeConditions(enabled, mode, groups.mapNotNull { it.group })
            else null

    /** Whether a group reads the name of a Wi-Fi network, also before the name is complete. */
    val usesWifiNames: Boolean
        get() = enabled && groups.any { it.network == GroupNetworkChoice.Wifi }

    val canAddGroup: Boolean
        get() = groups.size < MAX_CONDITION_GROUPS

    /** Whether a group before it is the same. */
    fun isRepeated(index: Int): Boolean =
        groups[index].group?.let { group -> groups.take(index).any { it.group == group } } == true

    /** What keeps the page from being saved can go also while the conditions are off. */
    fun canRemove(index: Int): Boolean =
        enabled || groups[index].problem != null || isRepeated(index)

    fun canAdd(group: HomeConditionGroup?): Boolean =
        group != null &&
            (canAddGroup || groups.any { it.isUntouched }) &&
            groups.none { it.group == group }

    /** A known group takes the place of the first one that is still empty. */
    fun withGroup(added: ConditionGroupDraft): HomeConditionsDraft {
        val empty = if (added.isUntouched) -1 else groups.indexOfFirst { it.isUntouched }
        return when {
            empty >= 0 ->
                copy(groups = groups.mapIndexed { i, group -> if (i == empty) added else group })
            canAddGroup -> copy(groups = groups + added)
            else -> this
        }
    }

    fun withoutGroup(id: String): HomeConditionsDraft =
        copy(groups = groups.filterNot { it.id == id })

    fun edited(
        id: String,
        edit: (ConditionGroupDraft) -> ConditionGroupDraft,
    ): HomeConditionsDraft = copy(groups = groups.map { if (it.id == id) edit(it) else it })

    /** Whether saving both would store the same. */
    fun savesSameAs(other: HomeConditionsDraft): Boolean =
        enabled == other.enabled &&
            mode == other.mode &&
            groups.map { it.content } == other.groups.map { it.content }

    override fun toString(): String = "HomeConditionsDraft(redacted)"

    companion object {
        fun from(conditions: HomeConditions) =
            HomeConditionsDraft(
                conditions.enabled,
                conditions.mode,
                conditions.groups.map(ConditionGroupDraft::from),
            )
    }
}

internal enum class HomeDraftMatch {
    Match,
    NoMatch,
    Unknown,
    WaitingForNetwork,
}

internal data class HomeDraftPreview(val match: HomeDraftMatch, val requestsConnection: Boolean)

/** What the conditions mean on this network. The daemon makes the real decision. */
internal fun previewConditions(
    conditions: HomeConditions,
    network: HomeConditionNetwork?,
): HomeDraftPreview {
    val matches = conditions.groups.map { matchGroup(it, network) }
    val match =
        when {
            network == null -> HomeDraftMatch.WaitingForNetwork
            HomeDraftMatch.Match in matches -> HomeDraftMatch.Match
            HomeDraftMatch.Unknown in matches -> HomeDraftMatch.Unknown
            else -> HomeDraftMatch.NoMatch
        }
    val requestsConnection =
        match != HomeDraftMatch.WaitingForNetwork &&
            when (conditions.mode) {
                HomeConditionMode.PauseOnMatch -> match != HomeDraftMatch.Match
                HomeConditionMode.ConnectOnlyOnMatch -> match == HomeDraftMatch.Match
            }
    return HomeDraftPreview(match, requestsConnection)
}

internal fun matchGroup(
    group: HomeConditionGroup,
    network: HomeConditionNetwork?,
): HomeDraftMatch {
    if (network == null) return HomeDraftMatch.WaitingForNetwork
    val isWifi = network.transport == HomeConditionTransport.Wifi
    val isNetwork =
        when (val wanted = group.network) {
            GroupNetwork.Any -> true
            GroupNetwork.AnyWifi -> isWifi
            is GroupNetwork.Wifi -> network.ssid == wanted.ssid
            GroupNetwork.Ethernet -> network.transport == HomeConditionTransport.Ethernet
        }
    return when {
        !hasRange(network, group.cidr) -> HomeDraftMatch.NoMatch
        isNetwork -> HomeDraftMatch.Match
        group.network is GroupNetwork.Wifi && isWifi && network.ssid == null ->
            HomeDraftMatch.Unknown
        else -> HomeDraftMatch.NoMatch
    }
}

private fun hasRange(network: HomeConditionNetwork, range: String?): Boolean {
    if (range == null) return true
    val isWifiOrCable =
        network.transport == HomeConditionTransport.Wifi ||
            network.transport == HomeConditionTransport.Ethernet
    val cidr = LocalCidr.parseNetwork(range).getOrNull()
    val hosts = network.addresses.mapNotNull { LocalCidr.parseAddress(it.substringBefore('/')) }
    return isWifiOrCable && cidr != null && hosts.any(cidr::contains)
}

/** The groups to offer for the network that the device is on. */
internal fun currentWifiGroup(network: HomeConditionNetwork?): HomeConditionGroup? =
    network?.ssid?.let { HomeConditionGroup(GroupNetwork.Wifi(it)) }

internal fun currentWifiSubnetGroup(network: HomeConditionNetwork?): HomeConditionGroup? =
    network
        ?.takeIf { it.transport == HomeConditionTransport.Wifi }
        ?.addresses
        ?.firstNotNullOfOrNull(::normalizeIpv4Cidr)
        ?.let { HomeConditionGroup(GroupNetwork.Any, it) }
