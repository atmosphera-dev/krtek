package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

internal class NotesDecoyViewModel(
    private val database: NotesDatabase,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
) : ViewModel() {
    private val state = MutableStateFlow(NotesUiState())
    val uiState = state.asStateFlow()

    init {
        updateNotes {}
    }

    fun create() = updateNotes { database.create(System.currentTimeMillis()) }

    fun activate(id: Long) = updateNotes { database.activate(id) }

    fun closeNote(id: Long) = updateNotes { database.closeNote(id) }

    fun save(id: Long, text: String) = updateNotes {
        database.save(id, text, System.currentTimeMillis())
    }

    fun delete(id: Long) = updateNotes { database.delete(id) }

    private fun updateNotes(operation: () -> Unit) {
        viewModelScope.launch {
            database.operations.withLock {
                val result =
                    withContext(ioDispatcher) {
                        runCatching {
                            operation()
                            database.list()
                        }
                    }
                state.value =
                    NotesUiState(result.getOrNull() ?: state.value.notes, result.isFailure)
            }
        }
    }
}

internal data class NotesUiState(val notes: List<DecoyNote>? = null, val error: Boolean = false)
