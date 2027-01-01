package net.mullvad.mullvadvpn.feature.lansharing.impl

import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import net.mullvad.mullvadvpn.lib.model.GroupNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionGroup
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

    private val home = checkNotNull(SsidIdentity.fromUserText(" Home Wi-Fi "))
    private val named = HomeConditionGroup(GroupNetwork.Wifi(home))
    private val range = HomeConditionGroup(GroupNetwork.Any, "10.4.200.0/26")
    private val ethernet = HomeConditionGroup(GroupNetwork.Ethernet)

    private fun draftOf(vararg groups: HomeConditionGroup, enabled: Boolean = true) =
        HomeConditionsDraft.from(HomeConditions(enabled, groups = groups.toList()))

    private fun HomeConditionsDraft.editLast(
        edit: (ConditionGroupDraft) -> ConditionGroupDraft
    ): HomeConditionsDraft = edited(groups.last().id, edit)

    @Test
    fun `should save the groups that were read without their old form`() {
        val saved =
            HomeConditions(
                enabled = true,
                mode = HomeConditionMode.ConnectOnlyOnMatch,
                groups =
                    listOf(
                        named,
                        range,
                        HomeConditionGroup(GroupNetwork.Wifi(home), "10.0.0.0/8"),
                        HomeConditionGroup(GroupNetwork.AnyWifi),
                        HomeConditionGroup(GroupNetwork.Ethernet, "10.4.0.0/16"),
                    ),
                ssids = listOf(home),
                cidrs = listOf("10.4.200.0/26"),
            )
        assertEquals(
            HomeConditions(true, saved.mode, saved.groups),
            HomeConditionsDraft.from(saved).conditions,
        )
        val none = draftOf(range, enabled = false).let { it.withoutGroup(it.groups.single().id) }
        assertEquals(HomeConditions(), none.conditions)
    }

    @Test
    fun `should say what a group still needs`() {
        val empty = HomeConditionsDraft(enabled = true)
        assertEquals(R.string.home_conditions_add_condition, empty.saveProblem)
        assertNull(empty.copy(enabled = false).saveProblem)
        val any = empty.withGroup(ConditionGroupDraft())
        assertEquals(R.string.home_conditions_incomplete, any.saveProblem)
        assertNull(any.conditions)
        for (choice in listOf(GroupNetworkChoice.AnyWifi, GroupNetworkChoice.Ethernet)) {
            assertNull(any.editLast { it.copy(network = choice) }.saveProblem)
        }
        val unnamed = any.editLast { it.copy(network = GroupNetworkChoice.Wifi) }
        assertEquals(R.string.home_conditions_invalid_ssid, unnamed.saveProblem)
        assertNull(unnamed.editLast { it.withWifiName("Home") }.saveProblem)
        val invalid = any.editLast { it.copy(range = "10.4.200.42") }
        assertEquals(R.string.home_conditions_invalid_cidr, invalid.saveProblem)
        val canonical = any.editLast { it.copy(range = " 10.4.200.42/26 ") }
        assertEquals(listOf(range), canonical.conditions?.groups)
    }

    @Test
    fun `should bring a typed name back and only save it with its network`() {
        val draft = draftOf(HomeConditionGroup(GroupNetwork.Wifi(home), "10.4.0.0/16"))
        val other = draft.editLast { it.copy(network = GroupNetworkChoice.Ethernet) }
        assertEquals(
            HomeConditionGroup(GroupNetwork.Ethernet, "10.4.0.0/16"),
            other.conditions?.groups?.single(),
        )
        val back = other.editLast { it.copy(network = GroupNetworkChoice.Wifi) }
        assertEquals(draft.conditions, back.conditions)
    }

    @Test
    fun `should keep the bytes of a name that is no text until it is edited`() {
        val bytes = checkNotNull(SsidIdentity.fromBytes(byteArrayOf(0, -1, 65)))
        val draft = draftOf(HomeConditionGroup(GroupNetwork.Wifi(bytes)))
        val same = draft.editLast { it.withWifiName(it.wifiName.text) }
        assertEquals(GroupNetwork.Wifi(bytes), same.conditions?.groups?.single()?.network)
        val edited = draft.editLast { it.withWifiName("Home") }
        assertEquals(
            GroupNetwork.Wifi(checkNotNull(SsidIdentity.fromUserText("Home"))),
            edited.conditions?.groups?.single()?.network,
        )
    }

    @Test
    fun `should mark the second of two equal groups and refuse to save them`() {
        val draft = draftOf(named, range).withGroup(ConditionGroupDraft(range = "10.4.200.61/26"))
        assertEquals(listOf(false, false, true), draft.groups.indices.map(draft::isRepeated))
        assertEquals(R.string.home_conditions_duplicate, draft.saveProblem)
        assertNull(draft.conditions)
        assertEquals(ConditionGroupMark.Repeated, draft.markOf(2, network = null))
        assertNull(draft.markOf(1, network = null))
    }

    @Test
    fun `should take 32 groups and no more`() {
        val groups = List(31) { HomeConditionGroup(GroupNetwork.Any, "10.$it.0.0/16") }
        val room = draftOf(*groups.toTypedArray())
        assertTrue(room.canAddGroup)
        val full = room.withGroup(ConditionGroupDraft())
        assertEquals(32, full.groups.size)
        assertFalse(full.canAddGroup)
        assertEquals(full, full.withGroup(ConditionGroupDraft()))
        // The last one is still empty, so the current network finds a place.
        assertTrue(full.canAdd(ethernet))
        val filled = full.withGroup(ConditionGroupDraft.from(ethernet))
        assertEquals(groups + ethernet, filled.conditions?.groups)
        assertFalse(filled.canAdd(named))
    }

    @Test
    fun `should fill the first empty group with the current network once`() {
        val draft = draftOf(range).withGroup(ConditionGroupDraft())
        assertTrue(draft.canAdd(named))
        assertFalse(draft.canAdd(range))
        assertFalse(draft.canAdd(null))
        val filled = draft.withGroup(ConditionGroupDraft.from(named))
        assertEquals(listOf(range, named), filled.conditions?.groups)
        val appended = filled.withGroup(ConditionGroupDraft.from(ethernet))
        assertEquals(listOf(range, named, ethernet), appended.conditions?.groups)
    }

    @Test
    fun `should compare what would be saved and otherwise what is typed`() {
        val draft = draftOf(range)
        assertTrue(draft.savesSameAs(draftOf(range)))
        assertTrue(draft.savesSameAs(draft.editLast { it.copy(range = "10.4.200.7/26") }))
        assertFalse(draft.savesSameAs(draft.editLast { it.copy(range = "10.4.200.") }))
        assertFalse(draft.savesSameAs(draft.copy(mode = HomeConditionMode.ConnectOnlyOnMatch)))
        assertFalse(draft.savesSameAs(draft.copy(enabled = false)))
        assertFalse(draftOf(range, named).savesSameAs(draftOf(named, range)))
    }

    @Test
    fun `should move the focus to the next group or the last one when a group goes`() {
        val draft = draftOf(named, range, ethernet)
        val ids = draft.groups.map { it.id }
        assertEquals(GroupFocus.Remove(ids[1]), draft.focusAfterRemoving(ids[0]))
        assertEquals(GroupFocus.Remove(ids[2]), draft.focusAfterRemoving(ids[1]))
        assertEquals(GroupFocus.Remove(ids[1]), draft.focusAfterRemoving(ids[2]))
        val single = draftOf(named)
        assertEquals(GroupFocus.AddGroup, single.focusAfterRemoving(single.groups[0].id))
    }

    @Test
    fun `should never move the focus to something that is locked while the conditions are off`() {
        val empty = ConditionGroupDraft()
        fun focusAfter(vararg groups: ConditionGroupDraft, removed: ConditionGroupDraft = empty) =
            HomeConditionsDraft(enabled = false, groups = groups.toList())
                .focusAfterRemoving(removed.id)
        val valid = ConditionGroupDraft.from(named)
        assertEquals(GroupFocus.Enable, focusAfter(empty))
        assertEquals(GroupFocus.Enable, focusAfter(valid, empty))
        assertEquals(GroupFocus.Enable, focusAfter(empty, valid))
        // This one can go, too.
        val other = ConditionGroupDraft()
        assertEquals(GroupFocus.Remove(other.id), focusAfter(empty, other))
        // Without the first one, the second one is no repetition any more.
        val same = ConditionGroupDraft.from(named)
        assertEquals(GroupFocus.Enable, focusAfter(valid, same, removed = same))
        val third = ConditionGroupDraft.from(named)
        assertEquals(GroupFocus.Remove(third.id), focusAfter(valid, same, third, removed = same))
    }

    @Test
    fun `should lock valid groups while the conditions are off`() {
        val off = draftOf(named, named, enabled = false).withGroup(ConditionGroupDraft())
        assertEquals(listOf(false, true, true), off.groups.indices.map(off::canRemove))
        val on = off.copy(enabled = true)
        assertTrue(on.groups.indices.all(on::canRemove))
    }

    private val wifi =
        HomeConditionNetwork(HomeConditionTransport.Wifi, home, listOf("10.4.200.42/26"))
    private val cable = wifi.copy(transport = HomeConditionTransport.Ethernet, ssid = null)
    private val cellular = cable.copy(transport = HomeConditionTransport.Cellular)

    @Test
    fun `should match a group only with everything in it`() {
        fun match(network: GroupNetwork, cidr: String?, on: HomeConditionNetwork?) =
            matchGroup(HomeConditionGroup(network, cidr), on)
        val inside = "10.4.200.42/32"
        val outside = "10.5.0.0/16"
        for (network in listOf(GroupNetwork.Any, GroupNetwork.AnyWifi, GroupNetwork.Wifi(home))) {
            assertEquals(HomeDraftMatch.Match, match(network, inside, wifi))
            assertEquals(HomeDraftMatch.NoMatch, match(network, outside, wifi))
        }
        assertEquals(HomeDraftMatch.NoMatch, match(GroupNetwork.Ethernet, inside, wifi))
        assertEquals(HomeDraftMatch.Match, match(GroupNetwork.Ethernet, null, cable))
        assertEquals(HomeDraftMatch.NoMatch, match(GroupNetwork.AnyWifi, null, cable))
        assertEquals(HomeDraftMatch.NoMatch, match(GroupNetwork.Any, inside, cellular))
        assertEquals(HomeDraftMatch.WaitingForNetwork, match(GroupNetwork.Any, inside, null))
        val unnamed = wifi.copy(ssid = null)
        assertEquals(HomeDraftMatch.Unknown, match(GroupNetwork.Wifi(home), inside, unnamed))
        assertEquals(HomeDraftMatch.NoMatch, match(GroupNetwork.Wifi(home), outside, unnamed))
        assertEquals(HomeDraftMatch.NoMatch, match(GroupNetwork.Wifi(home), null, cable))
    }

    @Test
    fun `should preview both modes from the group that says most`() {
        val pause = HomeConditions(true, groups = listOf(named, range))
        val connect = pause.copy(mode = HomeConditionMode.ConnectOnlyOnMatch)
        val unknown = wifi.copy(ssid = null, addresses = emptyList())
        assertEquals(
            HomeDraftPreview(HomeDraftMatch.Match, false),
            previewConditions(pause, wifi.copy(ssid = null)),
        )
        assertEquals(
            HomeDraftPreview(HomeDraftMatch.Unknown, true),
            previewConditions(pause, unknown),
        )
        assertTrue(previewConditions(connect, wifi).requestsConnection)
        assertFalse(previewConditions(connect, unknown).requestsConnection)
        assertEquals(
            HomeDraftPreview(HomeDraftMatch.NoMatch, false),
            previewConditions(connect, cellular),
        )
        assertEquals(
            HomeDraftPreview(HomeDraftMatch.WaitingForNetwork, false),
            previewConditions(pause, null),
        )
    }

    @Test
    fun `should mark every group that matches now while the conditions are on`() {
        val draft = draftOf(named, ethernet, range).withGroup(ConditionGroupDraft())
        val matching = ConditionGroupMark.MatchesNow
        assertEquals(
            listOf(matching, null, matching, null),
            draft.groups.indices.map { draft.markOf(it, wifi) },
        )
        assertNull(draft.copy(enabled = false).markOf(0, wifi))
    }

    @Test
    fun `should offer the name and the subnet of the current wifi`() {
        assertEquals(named, currentWifiGroup(wifi))
        assertEquals(range, currentWifiSubnetGroup(wifi))
        assertNull(currentWifiGroup(wifi.copy(ssid = null)))
        assertNull(currentWifiGroup(null))
        assertNull(currentWifiSubnetGroup(cable))
        assertNull(currentWifiSubnetGroup(wifi.copy(addresses = emptyList())))
    }
}
