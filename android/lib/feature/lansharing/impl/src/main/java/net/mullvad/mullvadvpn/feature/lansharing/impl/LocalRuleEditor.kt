package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.lifecycle.SavedStateHandle
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/** The saved draft, including edits and discard confirmation for this screen. */
internal class LocalRuleEditor(
    private val savedStateHandle: SavedStateHandle,
    private val saving: StateFlow<Boolean>,
    private val error: MutableStateFlow<Int?>,
) {
    val state = savedStateHandle.getStateFlow(KEY, LocalEditorState())

    fun setState(value: LocalEditorState) {
        savedStateHandle[KEY] = value
    }

    fun updateDraft(update: (LocalRuleDraft) -> LocalRuleDraft) {
        if (saving.value) return
        val current = state.value
        current.draft?.let {
            val next = update(it)
            // Only editing the Wi-Fi names supersedes a pending "Use connected Wi-Fi" request.
            setState(
                if (next.wifiNames == it.wifiNames) current.copy(draft = next)
                else current.copy(draft = next, waitingForWifi = false, wifiMessage = null)
            )
        }
        error.value = null
    }

    fun close() {
        if (!saving.value) {
            val current = state.value
            setState(if (current.dirty) current.copy(confirmDiscard = true) else LocalEditorState())
            error.value = null
        }
    }

    fun discard() {
        if (!saving.value) setState(LocalEditorState())
    }

    fun keepEditing() = setState(state.value.copy(confirmDiscard = false))

    private companion object {
        const val KEY = "local-rule-editor"
    }
}
