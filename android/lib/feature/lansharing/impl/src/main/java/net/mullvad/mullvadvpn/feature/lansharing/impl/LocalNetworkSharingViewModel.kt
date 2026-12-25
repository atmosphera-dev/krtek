package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import java.util.UUID
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.WhileSubscribed
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.lib.common.Lc
import net.mullvad.mullvadvpn.lib.common.constant.VIEW_MODEL_STOP_TIMEOUT
import net.mullvad.mullvadvpn.lib.common.toLc
import net.mullvad.mullvadvpn.lib.model.LocalBypassRule
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.PrepareError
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
        get() = saving.value || permissionGate.isLaunched || editorOpen

    private val effects = Channel<LocalNetworkSharingSideEffect>(Channel.BUFFERED)
    val uiSideEffect = effects.receiveAsFlow()
    private val onRuleSaved: suspend (LocalBypassRule) -> Unit = { rule ->
        effects.send(LocalNetworkSharingSideEffect.RequestLocalAccess(rule.ssidIds.isNotEmpty()))
    }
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
            { before, after -> accessRequestFor(before, after)?.let { effects.send(it) } },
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
            policyChanges,
            onRuleSaved,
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
        viewModelScope.launch {
            home.state
                .map { it is HomeTunnelEditor.Conditions }
                .distinctUntilChanged()
                .collectLatest { open ->
                    if (open) settingsRepository.observeLocalNetworkForEditor()
                }
        }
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
                    combine(saving, permissionGate.launched) { busy, launched -> busy || launched },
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
        val policy = settingsRepository.settingsUpdates.value?.localNetworkAccess ?: return
        val staged = dnsEditor.value.stagedLocalRule.takeIf { rule == null }
        val repairing = rule == null && (staged != null || policy.needsSplitDnsConnectionRepair)
        val blocked =
            if (staged == null) occupied || (!repairing && policy.validationError() != null)
            else
                saving.value ||
                    permissionGate.isLaunched ||
                    localEditorOpen ||
                    home.state.value != null
        if (blocked) return
        val original = rule?.let(LocalRuleDraft::from)
        val draft = staged ?: original ?: LocalRuleDraft(UUID.randomUUID().toString())
        ruleEditor.setState(
            LocalEditorState(draft, draft, original = original, repairingSplitDns = repairing)
        )
        error.value = null
    }

    fun save() {
        val state = editor.value
        val draft = state.draft?.takeUnless { saving.value } ?: return
        val rule = draft.rule()
        when {
            rule == null -> error.value = R.string.local_access_invalid_rule
            state.repairingSplitDns -> {
                if (splitDns.stageLocalRule(draft, rule.id)) {
                    ruleEditor.setState(LocalEditorState())
                }
            }
            else -> saveRule(state, rule)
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
                onRuleSaved(rule)
            },
        ) {
            replacement
        }
    }

    fun setPolicyEnabled(enabled: Boolean) {
        if (!permissionGate.isLaunched) policyChanges.change { it.copy(enabled = enabled) }
    }

    fun setExcludedAppsSkipLocalRules(skip: Boolean) {
        if (!permissionGate.isLaunched) {
            policyChanges.change { it.copy(skipLocalRulesForExcludedApps = skip) }
        }
    }

    fun onSplitDns(action: SplitDnsAction) {
        if (!permissionGate.isLaunched && !localEditorOpen && home.state.value == null) {
            splitDns.handle(action)
        }
    }

    fun onHomeTunnel(action: HomeTunnelAction) {
        when {
            action is HomeTunnelAction.Enabled ->
                home.handle(
                    action,
                    permissionGate,
                    enableExpected =
                        (uiState.value as? Lc.Content)?.value?.policy?.takeUnless { occupied },
                )
            !permissionGate.isLaunched -> home.handle(action, permissionGate)
        }
    }

    fun createVpnProfileResult(hasVpnPermission: Boolean) {
        viewModelScope.launch { permissionGate.complete(hasVpnPermission) }
    }

    internal fun markVpnPermissionLaunched(request: PrepareError.NotPrepared): Boolean =
        permissionGate.markLaunched(request)

    fun vpnPermissionLaunchFailed() {
        permissionGate.launchFailed()
    }

    fun requestDelete(rule: LocalBypassRule?) {
        if (saving.value || (rule != null && occupied)) return
        if (rule != null || deleteTarget.value != null) error.value = null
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
