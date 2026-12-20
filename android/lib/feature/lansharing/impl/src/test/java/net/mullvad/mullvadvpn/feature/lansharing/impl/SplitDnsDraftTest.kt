package net.mullvad.mullvadvpn.feature.lansharing.impl

import io.mockk.every
import io.mockk.mockkObject
import io.mockk.unmockkObject
import java.util.UUID
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import net.mullvad.mullvadvpn.lib.model.HomeDnsResolver
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.HomeTunnelDnsAssociation
import net.mullvad.mullvadvpn.lib.model.LocalBypassRule
import net.mullvad.mullvadvpn.lib.model.LocalCidr
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.SplitDnsDomain
import net.mullvad.mullvadvpn.lib.model.SplitDnsPathMode
import net.mullvad.mullvadvpn.lib.model.SplitDnsPolicy
import net.mullvad.mullvadvpn.lib.model.SsidIdentity
import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test

/** Draft plumbing only. Real Android ICU acceptance is instrumented separately. */
class SplitDnsDraftTest {
    private val rule =
        LocalBypassRule(
            UUID.randomUUID(),
            "My home",
            true,
            listOf(assertNotNull(LocalCidr.parse("192.168.1.0/24").getOrNull())),
            listOf(assertNotNull(SsidIdentity.fromUserText("My Wi-Fi"))),
        )
    private val policy =
        SplitDnsPolicy(true, listOf("home."), HomeDnsResolver.parse("192.168.1.1"), rule.id)

    @BeforeEach
    fun setUp() {
        // JVM Android stubs do not implement ICU. Supply explicit advisory
        // results, not a substitute normalizer or an IDNA acceptance claim.
        val advisory =
            mapOf(
                "home" to "home.",
                "home." to "home.",
                "HOME." to "home.",
                ".home" to "home.",
                "nas.home" to "nas.home.",
                "nas.home." to "nas.home.",
            )
        mockkObject(SplitDnsDomain)
        every { SplitDnsDomain.normalize(any()) } answers { advisory[firstArg<String>()] }
    }

    @AfterEach
    fun tearDown() {
        unmockkObject(SplitDnsDomain)
    }

    @Test
    fun `should show canonical suffixes without root dots and preserve the saved policy`() {
        val draft = SplitDnsDraft.from(policy)
        assertEquals("home", draft.domains.single().text)
        assertEquals("home", draft.domains.single().preview())
        assertEquals(policy, draft.policy(listOf(rule)))
    }

    @Test
    fun `should strip only canonical root dots in the summary and editor`() {
        assertEquals("home", splitDnsDomainDisplay("home."))
        assertEquals("HOME.", splitDnsDomainDisplay("HOME."))
        assertEquals("https://home.", splitDnsDomainDisplay("https://home."))
    }

    @Test
    fun `should retain exact invalid represented text for repair`() {
        val invalid = "  https://wrong.example/  "
        val draft = SplitDnsDraft.from(policy.copy(suffixes = listOf(invalid)))
        assertEquals(invalid, draft.domains.single().text)
        assertNull(draft.domains.single().preview())
        assertNull(draft.policy(listOf(rule)))
        assertEquals(invalid, draft.domains.single().text)
    }

    @Test
    fun `should flag repeated canonical identities without rejecting overlaps`() {
        val draft =
            SplitDnsDraft.from(policy).copy(domains = rows("HOME.", ".home", "nas.home", "home"))
        assertEquals(
            R.string.split_dns_duplicate_domain,
            draft.problem(LocalNetworkAccess(rules = listOf(rule))),
        )
        assertNull(draft.policy(listOf(rule)))
        assertEquals(
            listOf("home.", "nas.home."),
            draft.copy(domains = rows(".home", "nas.home")).policy(listOf(rule))?.suffixes,
        )
        assertEquals(listOf("HOME.", ".home", "nas.home", "home"), draft.domains.map { it.text })
    }

    @Test
    fun `should omit presentation blank and retain invalid text for correction`() {
        val draft = SplitDnsDraft.from(policy)
        assertEquals(policy, draft.copy(domains = rows("home", "")).policy(listOf(rule)))
        assertFalse(SplitDnsEditorState(draft.copy(domains = rows("home", "")), draft).dirty)
        for (invalid in listOf(" ", "*.home", "https://home/")) {
            assertNull(draft.copy(domains = rows("home", invalid)).policy(listOf(rule)))
        }
    }

    @Test
    fun `should preserve incomplete disabled configuration without enabling it`() {
        val empty = SplitDnsDraft.from(SplitDnsPolicy())
        assertEquals(SplitDnsPolicy(), empty.policy(emptyList()))
        val partial = empty.copy(domains = rows("home"))
        assertEquals(SplitDnsPolicy(suffixes = listOf("home.")), partial.policy(emptyList()))
        assertNull(partial.copy(enabled = true).policy(emptyList()))
    }

    @Test
    fun `should require all enabling fields and a valid association`() {
        val draft = SplitDnsDraft.from(policy)
        val alternatives =
            listOf(
                draft.copy(domains = emptyList()),
                draft.copy(homeResolver = ""),
                draft.copy(homeResolver = "router.home"),
                draft.copy(localRuleId = null),
                draft.copy(localRuleId = "not-a-uuid"),
                draft.copy(localRuleId = UUID.randomUUID().toString()),
            )
        alternatives.forEach { assertNull(it.policy(listOf(rule))) }
    }

    @Test
    fun `should preserve disabled and unconditional rules without changing their eligibility`() {
        val draft = SplitDnsDraft.from(policy)
        val alternatives =
            listOf(
                rule.copy(enabled = false),
                rule.copy(ssidIds = emptyList()),
            )
        alternatives.forEach { candidate ->
            val current = LocalNetworkAccess(rules = listOf(candidate))
            assertEquals(current.copy(splitDns = policy), draft.replacement(current))
            assertEquals(listOf(candidate), current.rules)
        }
    }

    @Test
    fun `should refuse a resolver outside the associated rule without broadening it`() {
        val uncovered =
            rule.copy(cidrs = listOf(assertNotNull(LocalCidr.parse("10.0.0.0/24").getOrNull())))
        val current = LocalNetworkAccess(rules = listOf(uncovered))
        assertNull(SplitDnsDraft.from(policy).replacement(current))
        assertEquals(listOf(uncovered), current.rules)
    }

    @Test
    fun `should replace only split DNS in the current complete Local policy`() {
        val other = rule.copy(id = UUID.randomUUID(), name = "Other network")
        val current =
            LocalNetworkAccess(
                enabled = false,
                rules = listOf(other, rule),
                skipLocalRulesForExcludedApps = false,
            )
        val replacement = assertNotNull(SplitDnsDraft.from(policy).replacement(current))
        assertEquals(current.copy(splitDns = policy), replacement)
        assertFalse(replacement.enabled)
        assertFalse(replacement.skipLocalRulesForExcludedApps)
        assertEquals(current.rules, replacement.rules)
        assertEquals(SplitDnsPolicy(), current.splitDns)
    }

    @Test
    fun `should refuse an invalid complete Local policy instead of repairing unrelated fields`() {
        val current = LocalNetworkAccess(rules = listOf(rule, rule))
        assertNull(SplitDnsDraft.from(policy).replacement(current))
        assertEquals(2, current.rules.size)
    }

    @Test
    fun `should require the selected Home profile without using Local route coverage`() {
        val home = homeTunnel()
        val current = LocalNetworkAccess(homeTunnels = listOf(home))
        val homePolicy =
            policy.copy(localRuleId = null, homeTunnel = HomeTunnelDnsAssociation(home.id))
        val draft =
            SplitDnsDraft.from(policy)
                .selectPath(SplitDnsPathMode.Tunnel, home.id.toString(), false)

        assertNull(draft.localRuleId)
        assertEquals(homePolicy, draft.replacement(current)?.splitDns)
        assertNull(draft.problem(current))

        val missing = current.copy(homeTunnels = emptyList())
        assertNull(draft.replacement(missing))
        assertEquals(R.string.split_dns_missing_home_tunnel, draft.problem(missing))
    }

    @Test
    fun `should preserve a disabled Home selection without a profile`() {
        val saved = SplitDnsPolicy(homeTunnel = HomeTunnelDnsAssociation(null))
        val current = LocalNetworkAccess(splitDns = saved)
        val draft = SplitDnsDraft.from(saved)

        assertEquals(SplitDnsPathMode.Tunnel, draft.path)
        assertEquals(saved, draft.replacement(current)?.splitDns)
        assertNotEquals(
            saved,
            draft.selectPath(SplitDnsPathMode.Local, null, false).replacement(current)?.splitDns,
        )
    }

    @Test
    fun `should retain both associations until a conflicting policy is repaired`() {
        val home = homeTunnel()
        val association = HomeTunnelDnsAssociation(home.id)
        val saved = policy.copy(homeTunnel = association)
        val current =
            LocalNetworkAccess(rules = listOf(rule), splitDns = saved, homeTunnels = listOf(home))
        val draft = SplitDnsDraft.from(saved)

        assertEquals(SplitDnsPathMode.Tunnel, draft.path)
        assertEquals(home.id.toString(), draft.homeTunnelId)
        assertEquals(rule.id.toString(), draft.localRuleId)
        assertNull(draft.replacement(current))
        assertEquals(R.string.split_dns_conflicting_paths, draft.problem(current))
        assertEquals(
            policy,
            draft.selectPath(SplitDnsPathMode.Local, null, false).replacement(current)?.splitDns,
        )
        assertEquals(
            saved.copy(localRuleId = null),
            draft
                .selectPath(SplitDnsPathMode.Tunnel, home.id.toString(), false)
                .replacement(current)
                ?.splitDns,
        )
    }

    @Test
    fun `should initialize each setup and prefer a resolver covered by both paths`() {
        val home =
            homeTunnel().let {
                it.copy(
                    peer = it.peer.copy(allowedIps = listOf("0.0.0.0/0")),
                    network =
                        it.network.copy(
                            dnsServers =
                                listOf("router.home", "10.0.0.2", "10.0.0.1", "192.168.1.1")
                        ),
                )
            }
        val empty = LocalNetworkAccess(supportsSplitDnsPathModes = true)
        val onlyLocal = empty.copy(rules = listOf(rule))
        val onlyTunnel = empty.copy(homeTunnels = listOf(home))
        val both = onlyLocal.copy(homeTunnels = listOf(home))
        assertEquals(emptyList(), splitDnsPaths(false, false))
        assertFalse(initialSplitDnsDraft(empty).enabled)
        assertEquals(SplitDnsPathMode.Local, initialSplitDnsDraft(onlyLocal).path)
        assertEquals(rule.id.toString(), initialSplitDnsDraft(onlyLocal).localRuleId)
        assertEquals(SplitDnsPathMode.Tunnel, initialSplitDnsDraft(onlyTunnel).path)
        assertEquals("10.0.0.1", initialSplitDnsDraft(onlyTunnel).homeResolver)
        val automatic = initialSplitDnsDraft(both)
        assertEquals(SplitDnsPathMode.Automatic, automatic.path)
        assertEquals("192.168.1.1", automatic.homeResolver)
        assertEquals(rule.id.toString(), automatic.selectedLocalRuleId(both.rules))
        assertEquals(emptyList(), automatic.domains)
        assertEquals(
            listOf(SplitDnsPathMode.Automatic, SplitDnsPathMode.Tunnel),
            splitDnsPaths(true, true, importing = true),
        )
    }

    @Test
    fun `should require a choice when rules overlap and retain an explicit unmatched rule`() {
        val second = rule.copy(id = UUID.randomUUID())
        val resolver = HomeDnsResolver.parse("192.168.1.1")
        val rules = listOf(rule, second)
        assertEquals(emptyList(), matchingLocalRulesForResolver(rules, null))
        assertEquals(rules, matchingLocalRulesForResolver(rules, resolver))
        val initial =
            initialSplitDnsDraft(LocalNetworkAccess(rules = rules))
                .copy(homeResolver = "192.168.1.1", domains = rows("home"))
        assertNull(initial.selectedLocalRuleId(rules))
        val explicit = initial.copy(localRuleId = second.id.toString(), explicitLocalRule = true)
        assertEquals(second.id.toString(), explicit.selectedLocalRuleId(listOf(rule)))
        assertNull(explicit.policy(listOf(rule)))
    }

    @Test
    fun `should keep existing range row identity when pasting multiple CIDRs`() {
        val original = RepeatedFieldRow("original", "")
        val tail = RepeatedFieldRow("tail", "10.0.0.0/24")
        val pasted = splitLocalRanges("192.168.1.0/24, bad\n172.16.4.0/24")
        val values = replaceRepeatedField(listOf(original, tail), 0, pasted)
        assertEquals(
            listOf("192.168.1.0/24", "bad", "172.16.4.0/24", tail.text),
            values.map { it.text },
        )
        assertEquals(original.id, values.first().id)
        assertEquals(tail, values.last())
    }

    @Test
    fun `should retain separate stable row identities for equal domain text`() {
        val draft = SplitDnsDraft.from(policy.copy(suffixes = listOf("home.", "home.")))
        assertNotEquals(draft.domains[0].id, draft.domains[1].id)
        val first = draft.domains[0]
        val second = draft.domains[1]
        assertEquals(first.id, first.copy(text = "nas.home").id)
        assertEquals(second, draft.copy(domains = listOf(second)).domains.single())
    }

    @Test
    fun `should close unchanged editors and preserve dirty edits for explicit discard`() {
        val draft = SplitDnsDraft.from(policy)
        val open = SplitDnsEditorState(draft, draft)
        assertFalse(open.dirty)
        assertEquals(SplitDnsEditorState(), open.requestClose())
        val edited = open.copy(draft = draft.copy(homeResolver = "192.168.1.2"))
        val closing = edited.requestClose()
        assertTrue(closing.dirty)
        assertTrue(closing.confirmDiscard)
        assertEquals(edited.draft, closing.draft)
        assertEquals(draft, closing.baseline)
        assertEquals(edited, closing.copy(confirmDiscard = false))
    }

    @Test
    fun `should treat row order enable and association changes as dirty`() {
        val draft = SplitDnsDraft.from(policy.copy(suffixes = listOf("home.", "nas.home.")))
        val changes =
            listOf(
                draft.copy(domains = draft.domains.reversed()),
                draft.copy(enabled = false),
                draft.copy(localRuleId = null),
            )
        changes.forEach { assertTrue(SplitDnsEditorState(it, draft).requestClose().confirmDiscard) }
    }

    @Test
    fun `should not print domain address or association in draft diagnostics`() {
        val draft = SplitDnsDraft.from(policy)
        assertEquals("SplitDnsDraft(redacted)", draft.toString())
        assertEquals("SplitDnsDomainDraft(redacted)", draft.domains.single().toString())
        assertEquals(
            "SplitDnsEditorState(dirty=false)",
            SplitDnsEditorState(draft, draft).toString(),
        )
    }

    @Test
    fun `should not print domains address or network in screen state diagnostics`() {
        val draft = SplitDnsDraft.from(policy)
        val text =
            LocalNetworkSharingUiState(
                    lanSharingEnabled = true,
                    policy = LocalNetworkAccess(rules = listOf(rule), splitDns = policy),
                    splitDnsEditor = SplitDnsEditorState(draft, draft),
                )
                .toString()
        for (secret in listOf("home", "192.168", "My home", "My Wi-Fi", rule.id.toString())) {
            assertFalse(secret in text, "Screen state diagnostics must stay redacted")
        }
    }

    private fun rows(vararg text: String): List<SplitDnsDomainDraft> = text.map {
        SplitDnsDomainDraft(UUID.randomUUID().toString(), it)
    }

    private fun homeTunnel() =
        HomeTunnel(
            id = UUID.randomUUID(),
            enabled = false,
            routedPrefixes = listOf("10.0.0.0/24"),
            peer =
                HomeTunnel.Peer(
                    allowedIps = listOf("192.168.1.1/32"),
                    endpointHost = "example.com",
                    endpointPort = 51820,
                    publicKey = List(32) { 0 },
                    persistentKeepalive = null,
                ),
            network = HomeTunnel.Network(listOf("10.0.0.2/32"), null, emptyList()),
            secretRef = UUID.randomUUID(),
        )
}
