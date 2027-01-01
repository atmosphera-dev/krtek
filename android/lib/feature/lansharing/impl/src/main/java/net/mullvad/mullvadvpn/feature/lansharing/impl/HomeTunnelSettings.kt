package net.mullvad.mullvadvpn.feature.lansharing.impl

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.lib.model.DeleteHomeTunnelError
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.SplitDnsPolicy
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository
import net.mullvad.mullvadvpn.lib.repository.VpnPermissionGate

/** Home policy controls, sharing one editor slot with the import lifecycle. */
internal class HomeTunnelSettings(
    private val repository: SettingsRepository,
    private val scope: CoroutineScope,
    private val saving: MutableStateFlow<Boolean>,
    private val error: MutableStateFlow<Int?>,
    private val otherEditorOpen: () -> Boolean,
    private val changes: LocalPolicyChanges,
) : AutoCloseable {
    private val editor = MutableStateFlow<HomeTunnelEditor?>(null)
    val state = editor.asStateFlow()
    private val imports = HomeImportSettings(repository, scope, saving, error, editor, changes)
    private val conditions =
        HomeConditionsSettings({ policy }, { !occupied }, saving, error, editor, changes)

    private val policy: LocalNetworkAccess?
        get() = repository.settingsUpdates.value?.localNetworkAccess

    private val occupied: Boolean
        get() = editor.value != null || saving.value || otherEditorOpen()

    fun handle(
        action: HomeTunnelAction,
        permissionGate: VpnPermissionGate,
        enableExpected: LocalNetworkAccess? = null,
    ) {
        when (action) {
            is HomeTunnelAction.Enabled -> toggleEnabled(action, permissionGate, enableExpected)
            is HomeTunnelAction.RouteThroughMullvad -> routeThroughMullvad(action)
            is HomeTunnelAction.EditRoutes -> editRoutes(action.profile)
            is HomeTunnelAction.Condition -> conditions.handle(action)
            is HomeTunnelAction.Delete -> delete(action.expected)
            is HomeTunnelAction.UpdateRoutes -> updateRoutes(action.prefixes)
            HomeTunnelAction.SaveRoutes -> saveRoutes()
            HomeTunnelAction.CloseRoutes ->
                editRouteState { if (it.dirty) it.copy(confirmDiscard = true) else null }
            HomeTunnelAction.DiscardRoutes -> editRouteState { null }
            HomeTunnelAction.KeepRoutes -> editRouteState { it.copy(confirmDiscard = false) }
            is HomeTunnelAction.BeginImport -> beginImport(action)
            is HomeTunnelAction.Import -> imports.handle(action)
        }
    }

    override fun close() = imports.clear()

    private fun beginImport(action: HomeTunnelAction.BeginImport) {
        val current = policy
        // Inline confirmation can replace invalid DNS and install its missing
        // connection in the same transaction. Other invalid policy stays locked.
        if (
            !occupied &&
                current != null &&
                current.copy(splitDns = SplitDnsPolicy()).validationError() == null
        ) {
            imports.begin(action.mode)
        }
    }

    private fun toggleEnabled(
        action: HomeTunnelAction.Enabled,
        permissionGate: VpnPermissionGate,
        expected: LocalNetworkAccess?,
    ) {
        if (action.enabled) {
            requestHomeEnable(action.profile, permissionGate, expected)
        } else {
            permissionGate.cancel()
            enabled(action.profile, enabled = false, expected = policy)
        }
    }

    private fun requestHomeEnable(
        profile: HomeTunnel,
        permissionGate: VpnPermissionGate,
        expected: LocalNetworkAccess?,
    ) {
        if (expected == null) return
        when {
            expected != policy -> error.value = R.string.local_access_conflict
            expected.validationError() == null && expected.matches(profile) && !profile.enabled ->
                scope.launch {
                    permissionGate.request {
                        if (expected != policy) {
                            error.value = R.string.local_access_conflict
                        } else {
                            enabled(profile, enabled = true, expected = expected)
                        }
                    }
                }
        }
    }

    private fun delete(expected: LocalNetworkAccess) {
        if (occupied || expected.homeTunnels.singleOrNull() == null) return
        when {
            policy != expected -> error.value = R.string.home_tunnel_delete_conflict
            expected.validationError() == null ->
                changes.save {
                    error.value =
                        repository.deleteHomeTunnel(expected).fold({ it.message() }, { null })
                }
        }
    }

    private fun enabled(profile: HomeTunnel, enabled: Boolean, expected: LocalNetworkAccess?) {
        if (occupied || expected == null) return
        if (expected.matches(profile) && profile.enabled != enabled) {
            changes.change(current = expected) { it.withHome(profile.copy(enabled = enabled)) }
        }
    }

    private fun routeThroughMullvad(action: HomeTunnelAction.RouteThroughMullvad) {
        if (occupied) return
        val expected = action.expected
        val profile = expected.homeTunnels.singleOrNull() ?: return
        when {
            expected != policy -> error.value = R.string.local_access_conflict
            profile.routeThroughMullvad != action.enabled ->
                changes.change(current = expected) {
                    it.withHome(profile.copy(routeThroughMullvad = action.enabled))
                }
        }
    }

    private fun editRoutes(profile: HomeTunnel) {
        if (occupied) return
        val current = policy ?: return
        if (current.matches(profile) && current.validationError() == null) {
            editor.value = HomeTunnelEditor.Routes(profile)
            error.value = null
        }
    }

    private fun updateRoutes(prefixes: List<String>) {
        when (editor.value) {
            is HomeTunnelEditor.Import -> imports.updateRoutes(prefixes)
            is HomeTunnelEditor.Routes ->
                editRouteState { it.copy(routedPrefixes = prefixes.toList()) }
            is HomeTunnelEditor.Conditions,
            null -> Unit
        }
    }

    private fun saveRoutes() {
        val draft =
            (editor.value as? HomeTunnelEditor.Routes)?.takeUnless {
                saving.value || it.confirmDiscard
            } ?: return
        val current = policy ?: return
        val problem = homeRangeProblem(draft.routedPrefixes, current.rules.flatMap { it.cidrs })
        when {
            !current.matches(draft.installed) -> error.value = R.string.local_access_conflict
            !draft.dirty -> editor.value = null
            problem != null -> error.value = problem.message
            else ->
                changes.change(current = current, onEditorSaved = { editor.value = null }) {
                    it.withHome(draft.installed.copy(routedPrefixes = draft.routedPrefixes))
                }
        }
    }

    private fun editRouteState(edit: (HomeTunnelEditor.Routes) -> HomeTunnelEditor.Routes?) {
        val current = editor.value as? HomeTunnelEditor.Routes ?: return
        if (!saving.value) {
            editor.value = edit(current)
            error.value = null
        }
    }
}

private class HomeConditionsSettings(
    private val policy: () -> LocalNetworkAccess?,
    private val canOpen: () -> Boolean,
    private val saving: MutableStateFlow<Boolean>,
    private val error: MutableStateFlow<Int?>,
    private val editor: MutableStateFlow<HomeTunnelEditor?>,
    private val changes: LocalPolicyChanges,
) {
    fun handle(action: HomeTunnelAction.Condition) {
        when (action) {
            is HomeTunnelAction.EditConditions -> open(action.profile)
            is HomeTunnelAction.UpdateConditions ->
                update {
                    error.value = null
                    it.copy(draft = action.update(it.draft))
                }
            HomeTunnelAction.SaveConditions -> save()
            HomeTunnelAction.CloseConditions ->
                update { if (it.dirty) it.copy(confirmDiscard = true) else null }
            HomeTunnelAction.DiscardConditions -> update { null }
            HomeTunnelAction.KeepConditions -> update { it.copy(confirmDiscard = false) }
        }
    }

    private fun open(profile: HomeTunnel) {
        val expected = policy() ?: return
        if (canOpen() && expected.matches(profile) && expected.validationError() == null) {
            editor.value =
                HomeTunnelEditor.Conditions(expected, HomeConditionsDraft(profile.conditions))
            error.value = null
        }
    }

    private fun update(edit: (HomeTunnelEditor.Conditions) -> HomeTunnelEditor.Conditions?) {
        val current = editor.value as? HomeTunnelEditor.Conditions ?: return
        if (!saving.value) editor.value = edit(current)
    }

    private fun save() {
        val current = editor.value as? HomeTunnelEditor.Conditions ?: return
        if (saving.value || current.confirmDiscard || current.draft.saveProblem != null) return
        if (current.expected != policy()) {
            error.value = R.string.local_access_conflict
        } else {
            val profile = current.expected.homeTunnels.single()
            changes.change(current.expected, onEditorSaved = { editor.value = null }) {
                // This editor only knows the old form. Without groups, it replaces the saved ones,
                // and an unchanged one keeps them.
                val conditions = current.draft.conditions.copy(groups = emptyList())
                it.withHome(profile.copy(conditions = conditions))
            }
        }
    }
}

// Only the exact installed profile may be changed, including its secret reference.
private fun LocalNetworkAccess.matches(profile: HomeTunnel) = homeTunnels.singleOrNull() == profile

private fun LocalNetworkAccess.withHome(profile: HomeTunnel) = copy(homeTunnels = listOf(profile))

private fun DeleteHomeTunnelError.message(): Int =
    when (this) {
        DeleteHomeTunnelError.Conflict -> R.string.home_tunnel_delete_conflict
        DeleteHomeTunnelError.InUseBySplitDns -> R.string.home_tunnel_delete_split_dns
        DeleteHomeTunnelError.Unknown -> R.string.home_tunnel_delete_error
    }
