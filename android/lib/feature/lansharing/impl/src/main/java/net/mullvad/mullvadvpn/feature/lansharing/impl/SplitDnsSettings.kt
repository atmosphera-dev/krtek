package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.lifecycle.SavedStateHandle
import java.util.UUID
import kotlinx.coroutines.flow.MutableStateFlow
import net.mullvad.mullvadvpn.lib.model.LocalBypassRule
import net.mullvad.mullvadvpn.lib.model.SplitDnsPathMode
import net.mullvad.mullvadvpn.lib.model.SplitDnsPolicy
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository

/** What the split DNS section asks for; the screen's ViewModel forwards each one here. */
sealed interface SplitDnsAction {
    data class Enabled(val enabled: Boolean) : SplitDnsAction

    data object Edit : SplitDnsAction

    class Update(val update: (SplitDnsDraft) -> SplitDnsDraft) : SplitDnsAction

    data object Save : SplitDnsAction

    data object Close : SplitDnsAction

    data object Discard : SplitDnsAction

    data object Keep : SplitDnsAction

    data object Retry : SplitDnsAction
}

/** Owns the DNS draft; persistence shares the Local screen's one whole-policy transaction. */
internal class SplitDnsSettings(
    private val repository: SettingsRepository,
    private val savedState: SavedStateHandle,
    private val saving: MutableStateFlow<Boolean>,
    private val error: MutableStateFlow<Int?>,
    private val changes: LocalPolicyChanges,
    private val onRuleSaved: suspend (LocalBypassRule) -> Unit,
) {
    private val editor = savedState.getStateFlow(SPLIT_DNS_EDITOR_KEY, SplitDnsEditorState())

    fun handle(action: SplitDnsAction) {
        when (action) {
            is SplitDnsAction.Enabled -> enabled(action.enabled)
            SplitDnsAction.Edit -> edit()
            is SplitDnsAction.Update -> update(action.update)
            SplitDnsAction.Save -> save()
            SplitDnsAction.Close -> close()
            SplitDnsAction.Discard -> discard()
            SplitDnsAction.Keep -> keep()
            SplitDnsAction.Retry -> changes.save { repository.retryLocalNetworkPolicy() }
        }
    }

    private fun edit() {
        // Allow repair of DNS-invalid represented reads, never invent missing Local settings.
        if (saving.value || editor.value.draft != null) return
        val policy =
            repository.settingsUpdates.value?.localNetworkAccess?.takeIf {
                val canEdit = it.copy(splitDns = SplitDnsPolicy()).validationError() == null
                val hasSettings =
                    it.splitDns != SplitDnsPolicy() ||
                        it.rules.isNotEmpty() ||
                        it.homeTunnels.isNotEmpty()
                canEdit && hasSettings
            } ?: return
        val fresh = policy.splitDns == SplitDnsPolicy()
        val draft = if (fresh) initialSplitDnsDraft(policy) else SplitDnsDraft.from(policy.splitDns)
        setEditor(SplitDnsEditorState(draft, draft, fresh = fresh))
        error.value = null
    }

    fun stageLocalRule(rule: LocalRuleDraft, id: UUID): Boolean {
        val policy = repository.settingsUpdates.value?.localNetworkAccess
        val state = editor.value
        if (
            policy == null ||
                (state.stagedLocalRule == null && !policy.needsSplitDnsConnectionRepair)
        ) {
            error.value = R.string.local_access_conflict
            return false
        }
        val baseline = SplitDnsDraft.from(policy.splitDns)
        val draft =
            state.draft
                ?: baseline
                    .selectPath(SplitDnsPathMode.Local, null, policy.supportsSplitDnsPathModes)
                    .copy(localRuleId = id.toString(), explicitLocalRule = true)
        setEditor(
            state.copy(draft = draft, baseline = state.baseline ?: baseline, stagedLocalRule = rule)
        )
        error.value = null
        return true
    }

    private fun update(update: (SplitDnsDraft) -> SplitDnsDraft) {
        if (saving.value) return
        editor.value.draft?.let { setEditor(editor.value.copy(draft = update(it))) }
        error.value = null
    }

    /** Turning on an incomplete policy opens its editor; nothing is saved until Save. */
    private fun enabled(enabled: Boolean) {
        val policy = repository.settingsUpdates.value?.localNetworkAccess ?: return
        val problem =
            policy.splitDns.copy(enabled = true).validationError(policy.rules, policy.homeTunnels)
        if (enabled && problem != null) {
            edit()
            update { it.copy(enabled = true) }
        } else {
            changes.change { it.copy(splitDns = it.splitDns.copy(enabled = enabled)) }
        }
    }

    private fun save() {
        val current = repository.settingsUpdates.value?.localNetworkAccess
        val state = editor.value
        val draft = state.draft
        if (current == null || draft == null || saving.value) return
        val stored = SplitDnsDraft.from(current.splitDns)
        val candidate = state.policyWithStagedRule(current)
        val problem = candidate?.let { draft.copy(enabled = true).problem(it) }
        val replacement = candidate?.let(draft::replacement)
        val savedChanged =
            if (state.fresh) current.splitDns != SplitDnsPolicy()
            else state.baseline?.let { !stored.sameContent(it) } == true
        when {
            savedChanged -> {
                // Saved DNS changed behind this draft: keep the draft; a second Save decides.
                setEditor(state.copy(baseline = stored, fresh = false))
                error.value = R.string.local_access_conflict
            }
            candidate == null -> error.value = R.string.local_access_conflict
            problem != null || replacement == null ->
                error.value = problem ?: R.string.split_dns_invalid
            else ->
                changes.change(
                    current = current,
                    onEditorSaved = {
                        setEditor(SplitDnsEditorState())
                        state.stagedLocalRule?.rule()?.let { onRuleSaved(it) }
                    },
                ) {
                    replacement
                }
        }
    }

    private fun close() {
        if (!saving.value) {
            setEditor(editor.value.requestClose())
            error.value = null
        }
    }

    private fun discard() {
        if (!saving.value) setEditor(SplitDnsEditorState())
    }

    private fun keep() = setEditor(editor.value.copy(confirmDiscard = false))

    private fun setEditor(value: SplitDnsEditorState) {
        savedState[SPLIT_DNS_EDITOR_KEY] = value
    }
}

internal const val SPLIT_DNS_EDITOR_KEY = "split-dns-editor"
