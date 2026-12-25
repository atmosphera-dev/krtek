package net.mullvad.mullvadvpn.feature.appicon.impl

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.feature.appicon.impl.decoy.NotesEditor
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscationRepository
import net.mullvad.mullvadvpn.lib.common.Lc

class AppIconViewModel(
    private val appObfuscationRepository: AppObfuscationRepository,
    private val notes: NotesEditor,
) : ViewModel() {

    private val applying = MutableStateFlow(false)
    private val blockedByUnsavedNote = MutableStateFlow<AppObfuscation?>(null)

    val uiState =
        combine(
                appObfuscationRepository.availableObfuscations,
                appObfuscationRepository.currentAppObfuscation,
                applying,
                blockedByUnsavedNote,
            ) { availableObfuscations, currentAppObfuscation, applying, blockedByUnsavedNote ->
                Lc.Content(
                    AppIconUiState(
                        availableObfuscations = availableObfuscations,
                        currentAppObfuscation = currentAppObfuscation,
                        applyingChange = applying,
                        blockedByUnsavedNote = blockedByUnsavedNote,
                    )
                )
            }
            .stateIn(
                scope = viewModelScope,
                started = SharingStarted.WhileSubscribed(),
                initialValue = Lc.Loading(Unit),
            )

    fun setAppObfuscation(appObfuscation: AppObfuscation) {
        viewModelScope.launch {
            if (appObfuscation != appObfuscationRepository.currentAppObfuscation.value) {
                applying.emit(true)
                // The switch closes the app, and an unsaved note with it
                if (notes.saveDraft()) {
                    appObfuscationRepository.setAppObfuscation(appObfuscation)
                } else {
                    blockedByUnsavedNote.emit(appObfuscation)
                    applying.emit(false)
                }
            }
        }
    }

    fun retryBlockedSwitch() {
        takeBlockedSwitch()?.let(::setAppObfuscation)
    }

    fun discardNoteAndSwitch() {
        takeBlockedSwitch()?.let {
            notes.discardDraft()
            setAppObfuscation(it)
        }
    }

    fun cancelBlockedSwitch() {
        takeBlockedSwitch()
    }

    private fun takeBlockedSwitch(): AppObfuscation? =
        blockedByUnsavedNote.value.also { blockedByUnsavedNote.value = null }
}
