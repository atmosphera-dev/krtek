package net.mullvad.mullvadvpn.feature.lansharing.impl

import java.util.UUID
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.SsidIdentity
import org.junit.jupiter.api.Test

class LocalRuleMutationsTest {
    private val rule =
        checkNotNull(LocalRuleDraft(UUID.randomUUID().toString(), addresses = "10.0.0.0/8").rule())
    private val original = LocalRuleDraft.from(rule)
    private val edited = rule.copy(name = "Edited")
    private val other = rule.copy(id = UUID.randomUUID(), name = "Other")
    private val policy = LocalNetworkAccess(rules = listOf(rule, other))

    @Test
    fun `ensure unchanged edit preserves rule order and unrelated policy fields`() {
        val current = policy.copy(enabled = true, skipLocalRulesForExcludedApps = false)
        assertEquals(
            current.copy(rules = listOf(edited, other)),
            LocalRuleMutations.save(current, original, edited),
        )
    }

    @Test
    fun `ensure existing edit refuses changed removed and mismatched original rules`() {
        assertNull(LocalRuleMutations.save(policy.copy(rules = listOf(edited)), original, edited))
        assertNull(LocalRuleMutations.save(policy.copy(rules = listOf(other)), original, edited))
        assertNull(LocalRuleMutations.save(policy, LocalRuleDraft.from(other), edited))
    }

    @Test
    fun `ensure new rule appends only when its id is absent`() {
        assertNull(LocalRuleMutations.save(policy, null, edited))
        val current = policy.copy(rules = listOf(other))
        assertEquals(
            current.copy(rules = listOf(other, edited)),
            LocalRuleMutations.save(current, null, edited),
        )
    }

    @Test
    fun `ensure snapshot compares raw ssid bytes rather than their display text`() {
        val binary = assertNotNull(SsidIdentity.fromBytes(byteArrayOf(-1, 0, -2)))
        val saved = rule.copy(ssidIds = listOf(binary))
        val snapshot = LocalRuleDraft.from(saved)
        assertEquals(saved, snapshot.rule())
        val current = policy.copy(rules = listOf(saved))
        assertEquals(current, LocalRuleMutations.save(current, snapshot, saved))
        val text = assertNotNull(SsidIdentity.fromUserText(binary.displayText()))
        val changed = current.copy(rules = listOf(saved.copy(ssidIds = listOf(text))))
        assertNull(LocalRuleMutations.save(changed, snapshot, saved))
        assertNull(LocalRuleMutations.delete(changed, LocalRuleDeleteTarget(snapshot), rule.id))
    }

    @Test
    fun `ensure delete requires exact target and matching confirmation id`() {
        val target = LocalRuleDeleteTarget(original)
        assertNull(LocalRuleMutations.delete(policy, null, rule.id))
        assertNull(LocalRuleMutations.delete(policy, target, other.id))
        assertNull(LocalRuleMutations.delete(policy.copy(rules = listOf(edited)), target, rule.id))
        assertNull(LocalRuleMutations.delete(policy.copy(rules = listOf(other)), target, rule.id))
        assertEquals(
            policy.copy(rules = listOf(other)),
            LocalRuleMutations.delete(policy, target, rule.id),
        )
    }
}
