package net.mullvad.mullvadvpn.feature.lansharing.impl

import java.util.UUID
import net.mullvad.mullvadvpn.lib.model.LocalBypassRule
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess

/** Rule ownership checks precede whole-policy CAS; null means the displayed rule changed. */
internal object LocalRuleMutations {
    fun save(
        current: LocalNetworkAccess,
        original: LocalRuleDraft?,
        rule: LocalBypassRule,
    ): LocalNetworkAccess? {
        val stored = current.rules.find { it.id == rule.id }?.let(LocalRuleDraft::from)
        if (stored != original || (original != null && original.id != rule.id.toString())) {
            return null
        }
        val rules =
            if (original == null) current.rules + rule
            else current.rules.map { if (it.id == rule.id) rule else it }
        return current.copy(rules = rules)
    }

    fun delete(
        current: LocalNetworkAccess,
        target: LocalRuleDeleteTarget?,
        id: UUID,
    ): LocalNetworkAccess? {
        if (target == null || target.id != id.toString()) return null
        val stored = current.rules.find { it.id == id }?.let(LocalRuleDraft::from)
        return if (stored == target.original)
            current.copy(rules = current.rules.filterNot { it.id == id })
        else null
    }
}
