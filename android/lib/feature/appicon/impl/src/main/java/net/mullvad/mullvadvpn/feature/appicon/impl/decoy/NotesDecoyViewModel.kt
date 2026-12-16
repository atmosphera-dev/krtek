package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.mapNotNull
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

internal class NotesDecoyViewModel(
    private val database: NotesDatabase,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
) : ViewModel() {
    private val state = MutableStateFlow(NotesUiState())
    val uiState = state.asStateFlow()
    val uiSideEffect = uiState.mapNotNull { it.pendingExport }

    init {
        loadNotes(load = database::list)
    }

    fun create() = updateNotes { database.create(System.currentTimeMillis()) }

    fun activate(id: Long) = updateNotes { database.activate(id) }

    fun closeNote(id: Long) = flush(id, deactivate = true)

    fun exportNote(id: Long) = flush(id, deactivate = false)

    // Keep the commit pending until a resumed Notes route can launch the picker.
    fun consumeEditorExport(id: Long, export: (DecoyNote) -> Unit) {
        val current = state.value
        if (current.pendingExport != id) return
        state.value = current.copy(committing = false, pendingExport = null)
        current.notes?.single { it.id == id }?.let(export)
    }

    fun save(id: Long, text: String) {
        val current = state.value
        if (current.committing || current.editor?.id != id) return
        state.value = current.copy(draft = NotesDraft(id, text))
        updateNotes { database.save(id, text, System.currentTimeMillis()) }
    }

    fun delete(id: Long) {
        if (!state.value.committing) updateNotes { database.delete(id) }
    }

    private fun flush(id: Long, deactivate: Boolean) {
        val current = state.value
        val editor = current.editor ?: return
        if (current.committing || editor.id != id) return
        state.value = current.copy(committing = true)
        loadNotes(
            onComplete = { notes ->
                val pendingExport = id.takeIf { !deactivate && notes != null }
                state.value =
                    state.value.copy(
                        committing = pendingExport != null,
                        pendingExport = pendingExport,
                    )
            }
        ) {
            database.flush(id, editor.text, System.currentTimeMillis(), deactivate)
        }
    }

    private fun updateNotes(operation: () -> Unit) = loadNotes {
        operation()
        database.list()
    }

    private fun loadNotes(
        onComplete: (List<DecoyNote>?) -> Unit = {},
        load: () -> List<DecoyNote>,
    ) {
        viewModelScope.launch {
            val loaded =
                database.operations.withLock {
                    val result = withContext(ioDispatcher) { runCatching(load) }
                    val current = state.value
                    val notes = result.getOrNull() ?: current.notes
                    val active = notes?.let(::activeNote)
                    state.value =
                        current.copy(
                            notes = notes,
                            error = result.isFailure,
                            draft =
                                current.draft?.takeIf {
                                    active != null && it.id == active.id && it.text != active.text
                                },
                        )
                    result.getOrNull()
                }
            onComplete(loaded)
        }
    }
}

internal data class NotesDraft(val id: Long, val text: String)

internal data class NotesUiState(
    val notes: List<DecoyNote>? = null,
    val error: Boolean = false,
    val draft: NotesDraft? = null,
    val committing: Boolean = false,
    val pendingExport: Long? = null,
) {
    val editor: DecoyNote?
        get() =
            notes?.let(::activeNote)?.let { note ->
                draft?.takeIf { it.id == note.id }?.let { note.copy(text = it.text) } ?: note
            }
}
