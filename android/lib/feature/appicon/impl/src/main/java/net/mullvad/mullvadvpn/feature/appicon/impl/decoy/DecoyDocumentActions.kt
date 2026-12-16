package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.CreateDocument
import androidx.activity.result.contract.ActivityResultContracts.OpenDocument
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.koin.androidx.compose.koinViewModel

class DecoyDocumentActions
internal constructor(
    internal val exportNote: (DecoyNote) -> Unit,
    internal val exportArchive: () -> Unit,
    internal val importQuotes: () -> Unit,
    internal val exportQuotes: () -> Unit,
    internal val failure: DecoyMode?,
)

// The Android document picker stops the activity and relocks the nav stack.
// Register its results at the activity scope so they survive that transition.
@Composable
fun rememberDecoyDocumentActions(): DecoyDocumentActions {
    val viewModel: DecoyDocumentViewModel = koinViewModel()
    val failure by viewModel.uiState.collectAsStateWithLifecycle()
    var pendingNote by rememberSaveable { mutableStateOf<Long?>(null) }
    val note =
        rememberLauncherForActivityResult(CreateDocument("text/plain")) { uri ->
            val id = pendingNote
            pendingNote = null
            if (id != null && uri != null) viewModel.exportNote(uri, id)
        }
    val archive =
        rememberLauncherForActivityResult(CreateDocument("application/zip")) { uri ->
            uri?.let(viewModel::exportArchive)
        }
    val quoteImport =
        rememberLauncherForActivityResult(OpenDocument()) { uri ->
            uri?.let(viewModel::importQuotes)
        }
    val quoteExport =
        rememberLauncherForActivityResult(CreateDocument("text/plain")) { uri ->
            uri?.let(viewModel::exportQuotes)
        }
    return DecoyDocumentActions(
        exportNote = {
            pendingNote = it.id
            note.launch(noteExportName(it))
        },
        exportArchive = { archive.launch("notes.zip") },
        importQuotes = { quoteImport.launch(arrayOf("text/plain")) },
        exportQuotes = { quoteExport.launch("quotes.txt") },
        failure = failure,
    )
}

internal class DecoyDocumentViewModel(
    private val notes: NotesDatabase,
    private val quotes: QuoteStore,
    private val documents: DecoyDocuments,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
) : ViewModel() {
    private val failure = MutableStateFlow<DecoyMode?>(null)
    val uiState = failure.asStateFlow()

    fun exportNote(uri: Uri, id: Long) =
        transfer(DecoyMode.Notes) {
            val note = notes.operations.withLock { notes.list().single { it.id == id } }
            documents.write(uri) { it.write(note.text.encodeToByteArray()) }
        }

    fun exportArchive(uri: Uri) =
        transfer(DecoyMode.Notes) {
            val snapshot = notes.operations.withLock { notes.list() }
            documents.write(uri) { writeNotesArchive(it, snapshot) }
        }

    fun importQuotes(uri: Uri) =
        transfer(DecoyMode.Quote) {
            check(documents.read(uri, quotes::import))
        }

    fun exportQuotes(uri: Uri) =
        transfer(DecoyMode.Quote) {
            documents.write(uri, quotes::export)
        }

    private fun transfer(mode: DecoyMode, operation: suspend () -> Unit) {
        viewModelScope.launch {
            val result = withContext(ioDispatcher) { runCatching { operation() } }
            failure.value = mode.takeIf { result.isFailure }
        }
    }
}
