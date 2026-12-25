package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * Owns the notes on screen and the draft that is not written yet. It lives as long as the app, so
 * a draft whose save failed outlasts the Notes screen, and [saveDraft] can be asked for it before
 * something closes the app.
 */
class NotesEditor(
    private val database: NotesDatabase,
    private val scope: CoroutineScope,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
) {
    private val state = MutableStateFlow(NotesUiState())
    internal val uiState = state.asStateFlow()
    private var exportRequest: Long? = null

    /** Reads the notes, and tries again to write a draft that is still unsaved. */
    fun open() {
        val draft = state.value.draft
        updateNotes(draftToAcknowledge = draft) { draft?.let(database::save) }
    }

    fun create() = updateNotes { database.create(System.currentTimeMillis()) }

    fun activate(id: Long) = updateNotes { database.activate(id) }

    /** Forgets an export nobody is left to finish. */
    fun abandonExport() {
        exportRequest = null
        val current = state.value
        if (current.pendingExport != null) {
            state.value = current.copy(committing = false, pendingExport = null)
        }
    }

    // Keep the commit pending until a resumed Notes route can launch the picker.
    internal fun consumeEditorExport(id: Long, export: (DecoyNote) -> Unit) {
        val current = state.value
        if (current.pendingExport != id) return
        state.value = current.copy(committing = false, pendingExport = null)
        current.notes?.single { it.id == id }?.let(export)
    }

    fun save(id: Long, text: String) {
        val current = state.value
        if (current.committing || current.editor?.id != id) return
        val draft = NotesDraft(id, text)
        state.value = current.copy(draft = draft)
        updateNotes(draftToAcknowledge = draft) { database.save(draft) }
    }

    fun delete(id: Long) {
        if (!state.value.committing) updateNotes { database.delete(id) }
    }

    /**
     * Writes the unsaved draft, after every change requested before. Returns false when that fails,
     * and then the draft stays. Without a draft this does nothing.
     */
    suspend fun saveDraft(): Boolean {
        var saved = true
        while (saved && state.value.draft != null) {
            database.operations.withLock {
                state.value.draft?.let { draft ->
                    val notes =
                        update(draftToAcknowledge = draft) {
                            database.save(draft)
                            database.list()
                        }
                    saved = notes != null
                }
            }
        }
        return saved
    }

    fun discardDraft() {
        state.value = state.value.copy(draft = null)
    }

    /** Writes the note, then closes it ([deactivate]) or requests its export. */
    fun flush(id: Long, deactivate: Boolean) {
        val current = state.value
        val editor = current.editor ?: return
        if (current.committing || editor.id != id) return
        state.value = current.copy(committing = true)
        exportRequest = id.takeIf { !deactivate }
        loadNotes(
            draftToAcknowledge = current.draft,
            onComplete = { notes ->
                val pendingExport = id.takeIf { it == exportRequest && notes != null }
                state.value =
                    state.value.copy(
                        committing = pendingExport != null,
                        pendingExport = pendingExport,
                    )
            },
        ) {
            database.flush(id, editor.text, System.currentTimeMillis(), deactivate)
        }
    }

    private fun updateNotes(draftToAcknowledge: NotesDraft? = null, operation: () -> Unit) =
        loadNotes(draftToAcknowledge = draftToAcknowledge) {
            operation()
            database.list()
        }

    private fun loadNotes(
        draftToAcknowledge: NotesDraft? = null,
        onComplete: (List<DecoyNote>?) -> Unit = {},
        load: () -> List<DecoyNote>,
    ) {
        // Queue for the lock right here, so that changes are written in the order they were made
        scope.launch(start = CoroutineStart.UNDISPATCHED) {
            onComplete(database.operations.withLock { update(draftToAcknowledge, load) })
        }
    }

    // Only call this while holding the lock of the database operations.
    private suspend fun update(
        draftToAcknowledge: NotesDraft?,
        load: () -> List<DecoyNote>,
    ): List<DecoyNote>? {
        val result = withContext(ioDispatcher) { runCatching(load) }
        val current = state.value
        val notes = result.getOrNull() ?: current.notes
        val active = notes?.let(::activeNote)
        val acknowledgedDraft = draftToAcknowledge.takeIf { result.isSuccess }
        state.value =
            current.copy(
                notes = notes,
                error = result.isFailure,
                draft = current.draft?.takeIf { it.id == active?.id && it !== acknowledgedDraft },
            )
        return result.getOrNull()
    }
}

private fun NotesDatabase.save(draft: NotesDraft) =
    save(draft.id, draft.text, System.currentTimeMillis())

// Equal text can come from separate edits, so drafts use reference identity.
internal class NotesDraft(val id: Long, val text: String)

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
