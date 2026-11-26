package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import java.util.UUID
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.WhileSubscribed
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.stateIn
import net.mullvad.mullvadvpn.lib.common.Lc
import net.mullvad.mullvadvpn.lib.common.constant.VIEW_MODEL_STOP_TIMEOUT
import net.mullvad.mullvadvpn.lib.common.toLc
import net.mullvad.mullvadvpn.lib.model.LocalBypassRule
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.SetLocalNetworkAccessError
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository

class LocalNetworkSharingViewModel(
    private val isModal: Boolean,
    private val settingsRepository: SettingsRepository,
    private val savedStateHandle: SavedStateHandle,
) : ViewModel() {

    private val editor = savedStateHandle.getStateFlow("local-rule-editor", LocalEditorState())
    private val dnsEditor =
        savedStateHandle.getStateFlow(SPLIT_DNS_EDITOR_KEY, SplitDnsEditorState())
    private val deleteTarget =
        savedStateHandle.getStateFlow<LocalRuleDeleteTarget?>("local-rule-delete", null)
    private val saving = MutableStateFlow(false)

    private val localEditorOpen: Boolean
        get() = editor.value.draft != null || deleteTarget.value != null

    private val editorOpen: Boolean
        get() = localEditorOpen || dnsEditor.value.draft != null || home.state.value != null

    /** One editor or save at a time. */
    private val occupied: Boolean
        get() = saving.value || editorOpen

    private val error = MutableStateFlow<Int?>(null)
    private val effects = Channel<LocalNetworkSharingSideEffect>(Channel.BUFFERED)
    val uiSideEffect = effects.receiveAsFlow()
    private val policyChanges =
        LocalPolicyChanges(
            settingsRepository,
            viewModelScope,
            saving,
            error,
            { editorOpen },
        )

    private val home =
        HomeTunnelSettings(
            settingsRepository,
            viewModelScope,
            saving,
            error,
            { localEditorOpen || dnsEditor.value.draft != null },
            policyChanges,
        )

    /** Split DNS draft and actions; shares this screen's saving, error and policy transaction. */
    private val splitDns =
        SplitDnsSettings(
            settingsRepository,
            savedStateHandle,
            saving,
            error,
            { localEditorOpen || home.state.value != null },
            policyChanges,
        )

    private val wifi =
        LocalWifiEditor(
            settingsRepository,
            viewModelScope,
            editor,
            savedStateHandle::setRuleEditor,
        ) {
            effects.send(LocalNetworkSharingSideEffect(true))
        }

    init {
        addCloseable(home)
    }

    val uiState =
        combine(
                settingsRepository.settingsUpdates.filterNotNull(),
                settingsRepository.localNetworkStatus,
                settingsRepository.homeTunnelStatus,
                combine(editor, deleteTarget, dnsEditor) { edit, target, dns ->
                    Triple(edit, target, dns)
                },
                combine(saving, error, home.state, ::Triple),
            ) { settings, status, homeStatus, editors, (busy, failure, homeEditor) ->
                LocalNetworkSharingUiState(
                        lanSharingEnabled = settings.allowLan,
                        isModal = isModal,
                        policy = settings.localNetworkAccess ?: LocalNetworkAccess(),
                        policyReadable = settings.localNetworkAccess != null,
                        status = status,
                        editor = editors.first,
                        saving = busy,
                        error = failure,
                        deleteTarget = editors.second,
                        splitDnsEditor = editors.third,
                        homeEditor = homeEditor,
                        homeTunnelStatus = homeStatus,
                    )
                    .toLc<Boolean, LocalNetworkSharingUiState>()
            }
            .stateIn(
                scope = viewModelScope,
                started = SharingStarted.WhileSubscribed(VIEW_MODEL_STOP_TIMEOUT),
                initialValue = Lc.Loading(isModal),
            )

    fun setLocalNetworkSharingEnabled(enable: Boolean) {
        if (!occupied) policyChanges.save { settingsRepository.setLocalNetworkSharing(enable) }
    }

    fun edit(rule: LocalBypassRule?) {
        val policy = settingsRepository.settingsUpdates.value?.localNetworkAccess
        if (occupied || policy == null || policy.validationError() != null) return
        val draft = rule?.let(LocalRuleDraft::from) ?: LocalRuleDraft(UUID.randomUUID().toString())
        savedStateHandle.setRuleEditor(LocalEditorState(draft, draft))
        error.value = null
    }

    fun updateDraft(update: (LocalRuleDraft) -> LocalRuleDraft) {
        if (saving.value) return
        editor.value.draft?.let {
            val next = update(it)
            // Only editing the Wi-Fi names supersedes a pending "Use connected Wi-Fi" request.
            savedStateHandle.setRuleEditor(
                if (next.wifiNames == it.wifiNames) editor.value.copy(draft = next)
                else editor.value.copy(draft = next, waitingForWifi = false, wifiMessage = null)
            )
        }
        error.value = null
    }

    fun closeEditor() {
        if (!saving.value) {
            savedStateHandle.setRuleEditor(
                if (editor.value.dirty) editor.value.copy(confirmDiscard = true)
                else LocalEditorState()
            )
            error.value = null
        }
    }

    fun discard() {
        if (!saving.value) savedStateHandle.setRuleEditor(LocalEditorState())
    }

    fun keepEditing() = savedStateHandle.setRuleEditor(editor.value.copy(confirmDiscard = false))

    fun save() {
        val draft = editor.value.draft ?: return
        val rule = draft.rule()
        if (rule == null) {
            error.value = R.string.local_access_invalid_rule
            return
        }
        policyChanges.change(
            onEditorSaved = {
                savedStateHandle.setRuleEditor(LocalEditorState())
                effects.send(LocalNetworkSharingSideEffect(rule.ssidIds.isNotEmpty()))
            }
        ) { current ->
            current.copy(
                rules =
                    if (current.rules.any { it.id == rule.id })
                        current.rules.map { if (it.id == rule.id) rule else it }
                    else current.rules + rule
            )
        }
    }

    fun setPolicyEnabled(enabled: Boolean) = policyChanges.change { it.copy(enabled = enabled) }

    fun setExcludedAppsSkipLocalRules(skip: Boolean) = policyChanges.change {
        it.copy(skipLocalRulesForExcludedApps = skip)
    }

    fun onSplitDns(action: SplitDnsAction) {
        splitDns.handle(action)
    }

    fun onHomeTunnel(action: HomeTunnelAction) {
        home.handle(action)
    }

    fun requestDelete(rule: LocalBypassRule?) {
        if (saving.value || (rule != null && occupied)) return
        val current =
            settingsRepository.settingsUpdates.value?.localNetworkAccess?.rules?.find {
                it.id == rule?.id
            }
        savedStateHandle["local-rule-delete"] = current?.let {
            LocalRuleDeleteTarget(it.id.toString(), it.name)
        }
    }

    fun delete(id: UUID) {
        val target = deleteTarget.value
        if (target != null && target.id != id.toString()) return
        requestDelete(null)
        policyChanges.change { it.copy(rules = it.rules.filterNot { rule -> rule.id == id }) }
    }

    fun useConnectedWifi() = wifi.useConnectedWifi()
}

private fun SavedStateHandle.setRuleEditor(value: LocalEditorState) {
    this["local-rule-editor"] = value
}

internal fun SetLocalNetworkAccessError.message(): Int =
    when (this) {
        SetLocalNetworkAccessError.Conflict -> R.string.local_access_conflict
        SetLocalNetworkAccessError.Invalid -> R.string.local_access_invalid_rule
        is SetLocalNetworkAccessError.Unknown -> R.string.local_access_save_failed
    }
