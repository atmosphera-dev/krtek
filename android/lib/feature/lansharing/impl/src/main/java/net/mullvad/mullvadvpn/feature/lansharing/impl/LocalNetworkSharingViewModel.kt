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
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.lib.common.Lc
import net.mullvad.mullvadvpn.lib.common.constant.VIEW_MODEL_STOP_TIMEOUT
import net.mullvad.mullvadvpn.lib.common.toLc
import net.mullvad.mullvadvpn.lib.model.LocalBypassRule
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.SetLocalNetworkAccessError
import net.mullvad.mullvadvpn.lib.repository.ConnectionProxy
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository
import net.mullvad.mullvadvpn.lib.repository.VpnPermissionGate

class LocalNetworkSharingViewModel(
    private val isModal: Boolean,
    private val settingsRepository: SettingsRepository,
    private val savedStateHandle: SavedStateHandle,
    connectionProxy: ConnectionProxy,
) : ViewModel() {

    private val saving = MutableStateFlow(false)
    private val error = MutableStateFlow<Int?>(null)
    internal val ruleEditor = LocalRuleEditor(savedStateHandle, saving, error)
    private val editor = ruleEditor.state
    private val dnsEditor =
        savedStateHandle.getStateFlow(SPLIT_DNS_EDITOR_KEY, SplitDnsEditorState())
    private val deleteTarget =
        savedStateHandle.getStateFlow<LocalRuleDeleteTarget?>("local-rule-delete", null)

    private val localEditorOpen: Boolean
        get() = editor.value.draft != null || deleteTarget.value != null

    private val editorOpen: Boolean
        get() = localEditorOpen || dnsEditor.value.draft != null || home.state.value != null

    /** One editor or save at a time. */
    private val occupied: Boolean
        get() = saving.value || permissionGate.pending.value || editorOpen

    private val effects = Channel<LocalNetworkSharingSideEffect>(Channel.BUFFERED)
    val uiSideEffect = effects.receiveAsFlow()
    private val permissionGate =
        VpnPermissionGate(
            connectionProxy::prepare,
            { effects.send(LocalNetworkSharingSideEffect.NotPrepared(it)) },
            { effects.send(LocalNetworkSharingSideEffect.PermissionDenied) },
        )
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
            ruleEditor::setState,
        ) {
            effects.send(LocalNetworkSharingSideEffect.RequestLocalAccess(true))
        }

    init {
        addCloseable(home)
        addCloseable(permissionGate)
    }

    val uiState =
        combine(
                settingsRepository.settingsUpdates.filterNotNull(),
                settingsRepository.localNetworkStatus,
                settingsRepository.homeTunnelStatus,
                combine(editor, deleteTarget, dnsEditor) { edit, target, dns ->
                    Triple(edit, target, dns)
                },
                combine(
                    combine(saving, permissionGate.pending) { busy, pending -> busy || pending },
                    error,
                    home.state,
                    ::Triple,
                ),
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
        val original = rule?.let(LocalRuleDraft::from)
        val draft = original ?: LocalRuleDraft(UUID.randomUUID().toString())
        ruleEditor.setState(LocalEditorState(draft, draft, original = original))
        error.value = null
    }

    fun save() {
        val state = editor.value
        val draft = state.draft?.takeUnless { saving.value } ?: return
        val rule = draft.rule()
        if (rule == null) {
            error.value = R.string.local_access_invalid_rule
        } else {
            saveRule(state, rule)
        }
    }

    private fun saveRule(state: LocalEditorState, rule: LocalBypassRule) {
        val current = settingsRepository.settingsUpdates.value?.localNetworkAccess ?: return
        val replacement = LocalRuleMutations.save(current, state.original, rule)
        if (replacement == null) {
            error.value = R.string.local_access_conflict
            return
        }
        policyChanges.change(
            current = current,
            onEditorSaved = {
                ruleEditor.setState(LocalEditorState())
                effects.send(
                    LocalNetworkSharingSideEffect.RequestLocalAccess(rule.ssidIds.isNotEmpty())
                )
            },
        ) {
            replacement
        }
    }

    fun setPolicyEnabled(enabled: Boolean) {
        if (!permissionGate.pending.value) policyChanges.change { it.copy(enabled = enabled) }
    }

    fun setExcludedAppsSkipLocalRules(skip: Boolean) {
        if (!permissionGate.pending.value) {
            policyChanges.change { it.copy(skipLocalRulesForExcludedApps = skip) }
        }
    }

    fun onSplitDns(action: SplitDnsAction) {
        if (!permissionGate.pending.value) splitDns.handle(action)
    }

    fun onHomeTunnel(action: HomeTunnelAction) {
        when {
            action is HomeTunnelAction.Enabled && !action.enabled -> {
                permissionGate.cancel()
                home.handle(action)
            }
            action is HomeTunnelAction.Enabled ->
                requestHomeEnable(
                    action,
                    (uiState.value as? Lc.Content)?.value?.policy?.takeUnless { occupied },
                )
            !permissionGate.pending.value -> home.handle(action)
        }
    }

    private fun requestHomeEnable(action: HomeTunnelAction.Enabled, expected: LocalNetworkAccess?) {
        if (expected == null) return
        when {
            expected != settingsRepository.settingsUpdates.value?.localNetworkAccess ->
                error.value = R.string.local_access_conflict
            expected.validationError() == null &&
                expected.homeTunnels.singleOrNull() == action.profile &&
                !action.profile.enabled ->
                viewModelScope.launch {
                    permissionGate.request {
                        if (
                            expected != settingsRepository.settingsUpdates.value?.localNetworkAccess
                        ) {
                            error.value = R.string.local_access_conflict
                        } else {
                            home.handle(action)
                        }
                    }
                }
        }
    }

    fun createVpnProfileResult(hasVpnPermission: Boolean) {
        viewModelScope.launch { permissionGate.complete(hasVpnPermission) }
    }

    fun vpnPermissionLaunchFailed() {
        permissionGate.launchFailed()
    }

    fun requestDelete(rule: LocalBypassRule?) {
        if (saving.value || (rule != null && occupied)) return
        savedStateHandle["local-rule-delete"] = rule?.let {
            LocalRuleDeleteTarget(LocalRuleDraft.from(it))
        }
    }

    fun delete(id: UUID) {
        val current =
            settingsRepository.settingsUpdates.value?.localNetworkAccess?.takeUnless {
                saving.value
            } ?: return
        val replacement = LocalRuleMutations.delete(current, deleteTarget.value, id)
        when {
            replacement == null -> error.value = R.string.local_access_conflict
            // Retain the non-editor mutation gate even though success now dismisses a dialog.
            current.validationError() == null ->
                policyChanges.change(
                    current = current,
                    onEditorSaved = { savedStateHandle["local-rule-delete"] = null },
                ) {
                    replacement
                }
        }
    }

    fun useConnectedWifi() = wifi.useConnectedWifi()
}

internal fun SetLocalNetworkAccessError.message(): Int =
    when (this) {
        SetLocalNetworkAccessError.Conflict -> R.string.local_access_conflict
        SetLocalNetworkAccessError.Invalid -> R.string.local_access_invalid_rule
        is SetLocalNetworkAccessError.Unknown -> R.string.local_access_save_failed
    }
