package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import androidx.lifecycle.ViewModel
import kotlinx.coroutines.flow.mapNotNull

internal class NotesDecoyViewModel(private val notes: NotesEditor) : ViewModel() {
    val uiState = notes.uiState
    val uiSideEffect = uiState.mapNotNull { it.pendingExport }

    init {
        notes.open()
    }

    fun create() = notes.create()

    fun activate(id: Long) = notes.activate(id)

    fun closeNote(id: Long) = notes.flush(id, deactivate = true)

    fun exportNote(id: Long) = notes.flush(id, deactivate = false)

    fun consumeEditorExport(id: Long, export: (DecoyNote) -> Unit) =
        notes.consumeEditorExport(id, export)

    fun save(id: Long, text: String) = notes.save(id, text)

    fun delete(id: Long) = notes.delete(id)

    override fun onCleared() = notes.abandonExport()
}
