package net.mullvad.mullvadvpn.feature.lansharing.impl

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository

/** One screen-wide save slot and whole-policy CAS for Local, split DNS and Home. */
internal class LocalPolicyChanges(
    private val settingsRepository: SettingsRepository,
    private val scope: CoroutineScope,
    private val saving: MutableStateFlow<Boolean>,
    private val error: MutableStateFlow<Int?>,
    private val onSaved: suspend (before: LocalNetworkAccess, after: LocalNetworkAccess) -> Unit =
        { _, _ ->
        },
    private val editorOpen: () -> Boolean,
) {
    /** If the caller has already checked the policy, pass that same snapshot as [current]. */
    fun change(
        current: LocalNetworkAccess? = settingsRepository.settingsUpdates.value?.localNetworkAccess,
        onEditorSaved: (suspend () -> Unit)? = null,
        update: (LocalNetworkAccess) -> LocalNetworkAccess,
    ) {
        if (saving.value || current == null) return
        // Only an explicit editor replacement may repair a representable invalid policy.
        // Switches cannot turn an unreadable/invalid policy into an editable default.
        if (onEditorSaved == null && (editorOpen() || current.validationError() != null)) return

        val replacement = update(current)
        if (replacement.validationError() != null) {
            error.value = R.string.local_access_invalid_rule
        } else {
            save {
                settingsRepository
                    .setLocalNetworkAccess(replacement, expected = current)
                    .fold(
                        { error.value = it.message() },
                        {
                            onEditorSaved?.invoke()
                            onSaved(current, replacement)
                        },
                    )
            }
        }
    }

    fun save(operation: suspend () -> Unit): Job? {
        if (saving.value) return null
        saving.value = true
        error.value = null
        return scope.launch {
            try {
                operation()
            } finally {
                saving.value = false
            }
        }
    }
}
