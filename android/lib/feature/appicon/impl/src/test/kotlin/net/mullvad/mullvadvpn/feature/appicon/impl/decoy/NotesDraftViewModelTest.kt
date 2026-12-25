package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import io.mockk.verifyOrder
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestCoroutineScheduler
import kotlinx.coroutines.test.setMain
import net.mullvad.mullvadvpn.lib.common.test.TestCoroutineRule
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.ExtendWith

@OptIn(ExperimentalCoroutinesApi::class)
@ExtendWith(TestCoroutineRule::class)
class NotesDraftViewModelTest {
    private val mainScheduler = TestCoroutineScheduler()
    private val ioScheduler = TestCoroutineScheduler()

    private val database: NotesDatabase = mockk()
    private var row = DecoyNote(id = 1L, text = "A", active = true, updatedAt = 0L)
    private val noteId = row.id
    private lateinit var notes: NotesEditor
    private lateinit var viewModel: NotesDecoyViewModel

    @BeforeEach
    fun setup() {
        // Pause Main separately from IO so each save result can publish before the next write.
        Dispatchers.setMain(StandardTestDispatcher(mainScheduler))
        every { database.operations } returns Mutex()
        every { database.list() } answers { listOf(row) }
        every { database.save(noteId, any(), any()) } answers
            {
                row = row.copy(text = secondArg(), updatedAt = thirdArg())
            }
        every { database.flush(noteId, any(), any(), any()) } answers
            {
                row = row.copy(text = secondArg(), active = row.active && !lastArg<Boolean>())
                listOf(row)
            }

        notes =
            NotesEditor(
                database,
                CoroutineScope(Dispatchers.Main),
                StandardTestDispatcher(ioScheduler),
            )
        viewModel = NotesDecoyViewModel(notes)
        mainScheduler.runCurrent()
        finishDatabaseOperation()
        assertEquals(row, viewModel.uiState.value.editor)
    }

    @Test
    fun `closing should save the latest draft when its text repeats an earlier edit`() {
        publishMiddleEdit()

        viewModel.closeNote(noteId)
        finishSaveAndFlush(deactivate = true)

        assertFalse(row.active)
        assertNull(viewModel.uiState.value.editor)
        assertEquals(row, viewModel.uiState.value.notes?.single())
        assertEquals("B", row.text, "All notes must persist the latest edit")
    }

    @Test
    fun `saving the draft should outlast every queued save`() {
        viewModel.save(noteId, "B")
        viewModel.save(noteId, "C")
        // Asked for in the same instant, before the main thread runs anything else
        val saving =
            CoroutineScope(Dispatchers.Main).async(start = CoroutineStart.UNDISPATCHED) {
                notes.saveDraft()
            }
        mainScheduler.runCurrent()
        assertTrue(saving.isActive)

        finishDatabaseOperation()
        assertEquals("B", row.text)
        assertTrue(saving.isActive)

        finishDatabaseOperation()
        assertEquals("C", row.text)
        assertTrue(saving.getCompleted())

        // No older text may be written after that
        finishDatabaseOperation()
        assertEquals("C", row.text)
        verify(exactly = 2) { database.save(noteId, any(), any()) }
    }

    @Test
    fun `a draft whose save failed should be shown and saved when notes open again`() {
        every { database.save(noteId, any(), any()) } throws IllegalStateException()
        viewModel.save(noteId, "B")
        mainScheduler.runCurrent()
        finishDatabaseOperation()
        assertEquals("A", row.text)

        // The first screen is gone, and the database works again
        every { database.save(noteId, any(), any()) } answers { row = row.copy(text = secondArg()) }
        val reopened = NotesDecoyViewModel(notes)
        assertEquals("B", reopened.uiState.value.editor?.text)
        mainScheduler.runCurrent()
        finishDatabaseOperation()

        assertEquals("B", row.text)
        assertFalse(reopened.uiState.value.error)
        assertNull(reopened.uiState.value.draft)
    }

    @Test
    fun `exporting should use the latest draft when its text repeats an earlier edit`() {
        publishMiddleEdit()

        viewModel.exportNote(noteId)
        finishSaveAndFlush(deactivate = false)

        assertTrue(row.active)
        assertEquals(noteId, viewModel.uiState.value.pendingExport)
        val exported = mutableListOf<DecoyNote>()
        viewModel.consumeEditorExport(noteId) { exported.add(it) }
        val exportedNote = exported.singleOrNull()
        assertEquals(row, exportedNote)
        assertNull(viewModel.uiState.value.pendingExport)
        assertFalse(viewModel.uiState.value.committing)
        assertEquals("B", exportedNote?.text, "Editor Export must deliver the latest edit")
    }

    private fun publishMiddleEdit() {
        viewModel.save(noteId, "B")
        mainScheduler.runCurrent()
        viewModel.save(noteId, "C")
        viewModel.save(noteId, "B")
        mainScheduler.runCurrent()
        verify(exactly = 0) { database.save(noteId, any(), any()) }

        finishDatabaseOperation()
        finishDatabaseOperation()

        assertEquals("C", viewModel.uiState.value.notes?.single()?.text)
        verify(exactly = 2) { database.save(noteId, any(), any()) }
        // The last B has the mutex now, but its write is still queued on IO.
    }

    private fun finishSaveAndFlush(deactivate: Boolean) {
        mainScheduler.runCurrent()
        finishDatabaseOperation()
        finishDatabaseOperation()
        verifyOrder {
            database.save(noteId, "B", any())
            database.save(noteId, "C", any())
            database.save(noteId, "B", any())
            database.flush(noteId, any(), any(), deactivate)
        }
    }

    private fun finishDatabaseOperation() {
        ioScheduler.runCurrent()
        mainScheduler.runCurrent()
    }
}
