package net.mullvad.mullvadvpn.lib.grpc.mapper

import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import mullvad_daemon.management_interface.HomeAmnezia
import mullvad_daemon.management_interface.HomeConditionGroup
import mullvad_daemon.management_interface.HomeConditions
import mullvad_daemon.management_interface.HomeTunnel
import mullvad_daemon.management_interface.LocalBypassRule
import mullvad_daemon.management_interface.LocalNetworkAccess
import mullvad_daemon.management_interface.LocalNetworkPolicyUpdate
import mullvad_daemon.management_interface.SplitDnsPolicy
import mullvad_daemon.management_interface.TunnelDnsAssociation
import okio.ByteString.Companion.toByteString
import org.junit.jupiter.api.Test

class LocalNetworkAccessMapperTest {
    @Test
    fun `should preserve Home host bits and incomplete or conflicting DNS associations`() {
        val home =
            HomeTunnel(
                id = "00000000-0000-0000-0000-000000000002",
                enabled = true,
                routed_prefixes = listOf("203.0.113.0/24"),
                peer_allowed_ips = listOf("::/0", "0.0.0.0/0"),
                addresses = listOf("192.168.40.17/24", "fd00::3/64"),
                endpoint_host = "home.example",
                endpoint_port = 51820,
                peer_public_key = ByteArray(32) { it.toByte() }.toByteString(),
                persistent_keepalive = 0,
                mtu = 1380,
                dns_servers = listOf("fd00::53"),
                secret_ref = "00000000-0000-0000-0000-000000000003",
            )
        val direct = "00000000-0000-0000-0000-000000000001"
        val disabled = SplitDnsPolicy(home_tunnel = TunnelDnsAssociation())
        val conflict =
            SplitDnsPolicy(
                enabled = true,
                suffixes = listOf("home.example."),
                home_resolver = "fd00::53",
                local_rule_id = direct,
                home_tunnel = TunnelDnsAssociation(profile_id = home.id),
            )
        for (split in listOf(disabled, conflict)) {
            val wire = policy().copy(home_tunnels = listOf(home), split_dns = split)
            assertEquals(wire, wire.toDomain().asExpected())
        }
    }

    @Test
    fun `should return AmneziaWG settings unchanged and never show them`() {
        val plain =
            HomeTunnel(
                id = "00000000-0000-0000-0000-000000000002",
                endpoint_host = "home.example",
                endpoint_port = 51820,
                peer_public_key = ByteArray(32).toByteString(),
                secret_ref = "00000000-0000-0000-0000-000000000003",
            )
        assertNull(plain.toDomainHomeTunnel().amnezia)
        // The daemon reads the text. Here even an unknown setting has to survive.
        val parameters = "Jc = 4711\nI1 = <b 0x4711> \nLater = 4711"
        for (amnezia in listOf(HomeAmnezia(parameters, true), HomeAmnezia())) {
            val sent = policy().copy(home_tunnels = listOf(plain.copy(amnezia = amnezia)))
            val wire = LocalNetworkAccess.ADAPTER.decode(LocalNetworkAccess.ADAPTER.encode(sent))
            val domain = wire.toDomain()
            assertEquals(sent, domain.asExpected())
            val edited =
                domain.copy(homeTunnels = domain.homeTunnels.map { it.copy(enabled = true) })
            assertEquals(amnezia, edited.fromDomain().home_tunnels.single().amnezia)
            val tunnel = domain.homeTunnels.single()
            for (shown in listOf(wire, amnezia, domain, tunnel, tunnel.amnezia)) {
                assertFalse(shown.toString().contains("4711"))
            }
        }
    }

    private val name = "486f6d65"
    private val range = "10.4.0.0/16"
    private val groups =
        listOf(
            HomeConditionGroup(HomeConditionGroup.Network.WIFI, ssid_hex = name),
            HomeConditionGroup(HomeConditionGroup.Network.ANY, cidr = range),
            HomeConditionGroup(HomeConditionGroup.Network.WIFI, ssid_hex = name, cidr = range),
            HomeConditionGroup(HomeConditionGroup.Network.ANY_WIFI),
            HomeConditionGroup(HomeConditionGroup.Network.ETHERNET, cidr = range),
        )

    private fun policy(conditions: HomeConditions) =
        policy()
            .copy(
                home_tunnels =
                    listOf(
                        HomeTunnel(
                            id = "00000000-0000-0000-0000-000000000002",
                            endpoint_host = "home.example",
                            endpoint_port = 51820,
                            peer_public_key = ByteArray(32).toByteString(),
                            secret_ref = "00000000-0000-0000-0000-000000000003",
                            conditions = conditions,
                        )
                    )
            )

    private fun HomeConditions.readAndReturned(): HomeConditions? =
        policy(this).toDomain().asExpected().home_tunnels.single().conditions

    @Test
    fun `should return condition groups and their old form as they were read`() {
        val saved =
            listOf(
                // The old form of these groups, which says less than they do.
                HomeConditions(
                    true,
                    ssid_hex = listOf(name),
                    cidrs = listOf(range),
                    groups = groups,
                ),
                // Conditions that an older version has saved.
                HomeConditions(
                    true,
                    ssid_hex = listOf(name),
                    cidrs = listOf(range),
                    groups = groups.take(2),
                ),
                // Neither duplicates nor too many of them are the business of reading.
                HomeConditions(true, groups = List(2) { groups[3] }),
                HomeConditions(
                    mode = HomeConditions.Mode.CONNECT_ONLY_ON_MATCH,
                    cidrs = listOf("0.0.0.0/32"),
                    groups =
                        List(33) {
                            HomeConditionGroup(
                                HomeConditionGroup.Network.ETHERNET,
                                cidr = "10.$it.0.0/16",
                            )
                        },
                ),
            )
        for (conditions in saved) assertEquals(conditions, conditions.readAndReturned())
    }

    @Test
    fun `should keep condition groups when another setting of the tunnel changes`() {
        val conditions = HomeConditions(true, cidrs = listOf(range), groups = groups.takeLast(1))
        val read = policy(conditions).toDomain()
        val edited =
            read.copy(homeTunnels = read.homeTunnels.map { it.copy(routeThroughMullvad = true) })
        assertEquals(conditions, edited.fromDomain().home_tunnels.single().conditions)
    }

    @Test
    fun `should reject condition groups that say nothing certain without echoing them`() {
        for (invalid in
            listOf(
                HomeConditionGroup(HomeConditionGroup.Network.WIFI),
                HomeConditionGroup(HomeConditionGroup.Network.WIFI, ssid_hex = "marker"),
                HomeConditionGroup(HomeConditionGroup.Network.ETHERNET, ssid_hex = name),
                HomeConditionGroup(HomeConditionGroup.Network.ANY, cidr = "marker"),
            )) {
            val error =
                assertFailsWith<IllegalArgumentException> {
                    policy(HomeConditions(true, groups = listOf(invalid))).toDomain()
                }
            assertFalse(error.toString().contains("marker"))
        }
    }

    private fun policy() =
        LocalNetworkAccess(
            enabled = true,
            skip_local_rules_for_excluded_apps = false,
            rules =
                listOf(
                    LocalBypassRule(
                        id = "00000000-0000-0000-0000-000000000001",
                        name = "private-rule",
                        enabled = true,
                        cidrs = listOf("192.168.240.0/28", "fe80::10/128"),
                        ssid_ids = listOf(byteArrayOf(0, -1, 65, 32).toByteString()),
                    )
                ),
        )

    @Test
    fun `should preserve wire policy and optional expected through encode decode and mapping`() {
        val wire = policy()
        for (expected in listOf(null, LocalNetworkAccess(), wire)) {
            val update =
                LocalNetworkPolicyUpdate(
                    policy = wire.toDomain().fromDomain(),
                    expected = expected?.toDomain()?.fromDomain(),
                )
            val decoded =
                LocalNetworkPolicyUpdate.ADAPTER.decode(
                    LocalNetworkPolicyUpdate.ADAPTER.encode(update)
                )
            assertEquals(update, decoded)
            assertEquals(wire.toDomain(), decoded.policy?.toDomain())
        }
        assertEquals(wire, wire.toDomain().fromDomain())
    }

    @Test
    fun `should reject malformed wire fields without echoing secrets`() {
        val rule = policy().rules[0]
        for (invalid in
            listOf(
                rule.copy(id = "private-marker"),
                rule.copy(id = "1-1-1-1-1"),
                rule.copy(cidrs = listOf("private-marker")),
                rule.copy(cidrs = listOf("192.168.241.27/24")),
                rule.copy(ssid_ids = listOf(ByteArray(33).toByteString())),
            )) {
            val error =
                assertFailsWith<IllegalArgumentException> {
                    policy().copy(rules = listOf(invalid)).toDomain()
                }
            assertFalse(error.toString().contains("private-marker"))
            assertFalse(error.toString().contains("192.168.241"))
        }
    }

    @Test
    fun `should enforce limits and rule validity before normalizing entries`() {
        val rule = policy().rules[0]
        for (invalid in
            listOf(
                rule.copy(name = "x".repeat(65)),
                rule.copy(cidrs = List(33) { rule.cidrs[0] }),
                rule.copy(ssid_ids = List(17) { rule.ssid_ids[0] }),
                rule.copy(cidrs = emptyList()),
            )) {
            assertFailsWith<IllegalArgumentException> {
                policy().copy(rules = listOf(invalid)).toDomain().fromDomain()
            }
        }
        assertFailsWith<IllegalArgumentException> {
            policy().copy(rules = List(65) { rule }).toDomain().fromDomain()
        }
        assertFailsWith<IllegalArgumentException> {
            policy().copy(rules = listOf(rule, rule)).toDomain().fromDomain()
        }
        val repeated =
            policy()
                .copy(
                    rules =
                        listOf(
                            rule.copy(
                                cidrs = rule.cidrs + rule.cidrs,
                                ssid_ids = rule.ssid_ids + rule.ssid_ids,
                            )
                        )
                )
        assertEquals(repeated, repeated.toDomain().fromDomain())
        assertEquals(
            net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess(),
            LocalNetworkAccess().toDomain(),
        )
    }

    @Test
    fun `should keep Local read errors separate from strict mutations`() {
        val rule = policy().rules.single()
        for (raw in
            listOf(
                policy().copy(enabled = false, rules = listOf(rule.copy(cidrs = emptyList()))),
                policy().copy(rules = listOf(rule, rule)),
                policy().copy(rules = listOf(rule.copy(name = "x".repeat(65)))),
            )) {
            val read = raw.toDomain()
            assertEquals(raw.enabled, read.enabled)
            assertEquals(raw.rules.map { it.name }, read.rules.map { it.name })
            kotlin.test.assertTrue(read.validationError() != null)
            assertFailsWith<IllegalArgumentException> { read.fromDomain() }
            assertEquals(raw, LocalNetworkPolicyUpdate(expected = read.asExpected()).expected)
        }
        assertEquals(policy(), policy().toDomain().fromDomain())
    }

    @Test
    fun `should default absent excluded apps preference on and retain explicit values`() {
        for (value in listOf(null, false, true)) {
            val raw = policy().copy(skip_local_rules_for_excluded_apps = value)
            val decoded = LocalNetworkAccess.ADAPTER.decode(LocalNetworkAccess.ADAPTER.encode(raw))
            assertEquals(value, decoded.skip_local_rules_for_excluded_apps)
            val read = decoded.toDomain()
            assertEquals(value ?: true, read.skipLocalRulesForExcludedApps)
            val canonical = raw.copy(skip_local_rules_for_excluded_apps = value ?: true)
            assertEquals(canonical, read.fromDomain())
            assertEquals(canonical, read.asExpected())
        }
        assertEquals(true, LocalNetworkAccess().toDomain().skipLocalRulesForExcludedApps)
        assertEquals(
            true,
            net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess().skipLocalRulesForExcludedApps,
        )
    }

    @Test
    fun `should round trip an invalid read as an exact expected token`() {
        val rule = policy().rules.single().copy(name = "x".repeat(65), cidrs = emptyList())
        val raw = policy().copy(rules = listOf(rule, rule))
        val read = raw.toDomain()
        assertEquals(raw, read.asExpected())
        assertEquals(read, read.asExpected().toDomain())
        assertFailsWith<IllegalArgumentException> { read.fromDomain() }
        val replacement = LocalNetworkAccess()
        val update = LocalNetworkPolicyUpdate(policy = replacement, expected = read.asExpected())
        assertEquals(
            update,
            LocalNetworkPolicyUpdate.ADAPTER.decode(
                LocalNetworkPolicyUpdate.ADAPTER.encode(update)
            ),
        )
    }
}
