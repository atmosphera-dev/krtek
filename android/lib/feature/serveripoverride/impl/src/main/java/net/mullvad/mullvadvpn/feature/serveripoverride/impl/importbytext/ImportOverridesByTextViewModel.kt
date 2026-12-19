package net.mullvad.mullvadvpn.feature.serveripoverride.impl.importbytext

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.lib.model.SettingsPatchError
import net.mullvad.mullvadvpn.lib.repository.RelayOverridesRepository

class ImportOverridesByTextViewModel(
    private val relayOverridesRepository: RelayOverridesRepository
) : ViewModel() {
    private val state = MutableStateFlow(ImportOverridesByTextUiState())
    private val result = Channel<SettingsPatchError?>(Channel.BUFFERED)

    val uiState = state.asStateFlow()
    val uiSideEffect = result.receiveAsFlow()

    fun updateText(value: String) {
        state.update { it.copy(text = value) }
    }

    fun importText() {
        val draft = state.value
        if (
            draft.text.isBlank() ||
                draft.busy ||
                !state.compareAndSet(draft, draft.copy(busy = true))
        ) {
            return
        }
        viewModelScope.launch {
            relayOverridesRepository
                .applySettingsPatch(draft.text)
                .fold(
                    ifLeft = { error ->
                        state.update { it.copy(busy = false) }
                        result.send(error)
                    },
                    ifRight = { result.send(null) },
                )
        }
    }
}

data class ImportOverridesByTextUiState(val text: String = "", val busy: Boolean = false)
