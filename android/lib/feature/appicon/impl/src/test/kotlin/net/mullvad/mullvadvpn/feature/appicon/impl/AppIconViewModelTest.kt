package net.mullvad.mullvadvpn.feature.appicon.impl

import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestCoroutineScheduler
import kotlinx.coroutines.test.setMain
import net.mullvad.mullvadvpn.feature.appicon.impl.decoy.DecoyNote
import net.mullvad.mullvadvpn.feature.appicon.impl.decoy.NotesDatabase
import net.mullvad.mullvadvpn.feature.appicon.impl.decoy.NotesEditor
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscationRepository
import net.mullvad.mullvadvpn.lib.common.Lc
import net.mullvad.mullvadvpn.lib.common.test.TestCoroutineRule
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.ExtendWith

@OptIn(ExperimentalCoroutinesApi::class)
@ExtendWith(TestCoroutineRule::class)
class AppIconViewModelTest {
    private val scheduler = TestCoroutineScheduler()
    private val dispatcher = StandardTestDispatcher(scheduler)

    private val identity = MutableStateFlow(AppObfuscation.NOTES)
    private val repository: AppObfuscationRepository = mockk {
        every { availableObfuscations } returns MutableStateFlow(AppObfuscation.entries)
        every { currentAppObfuscation } returns identity
        every { setAppObfuscation(any()) } answers { identity.value = firstArg() }
    }

    private var savedText = "Saved"
    private var canWrite = true
    private val database: NotesDatabase = mockk {
        every { operations } returns Mutex()
        every { list() } answers { listOf(DecoyNote(NOTE_ID, savedText, true, 0L)) }
        every { save(NOTE_ID, any(), any()) } answers
            {
                check(canWrite)
                savedText = secondArg()
            }
    }

    private lateinit var notes: NotesEditor
    private lateinit var viewModel: AppIconViewModel

    @BeforeEach
    fun setup() {
        Dispatchers.setMain(dispatcher)
        // A dispatcher of its own, so that a write does not finish before the caller goes on
        val ioDispatcher = StandardTestDispatcher(scheduler)
        notes = NotesEditor(database, CoroutineScope(dispatcher), ioDispatcher)
        viewModel = AppIconViewModel(repository, notes)
        CoroutineScope(dispatcher).launchCollect()
        notes.open()
        scheduler.advanceUntilIdle()
    }

    @Test
    fun `a failed save should block the switch and keep the draft`() {
        editWhileSavingFails()

        viewModel.setAppObfuscation(AppObfuscation.WEATHER)
        scheduler.advanceUntilIdle()

        assertEquals(AppObfuscation.NOTES, identity.value)
        assertEquals(DRAFT, notes.uiState.value.editor?.text)
        assertEquals(AppObfuscation.WEATHER, state().blockedByUnsavedNote)
        assertFalse(state().applyingChange)
    }

    @Test
    fun `a retry that saves the draft should let the switch go on`() {
        blockSwitch()

        viewModel.retryBlockedSwitch()
        scheduler.advanceUntilIdle()
        assertEquals(AppObfuscation.NOTES, identity.value)
        assertEquals(AppObfuscation.WEATHER, state().blockedByUnsavedNote)

        canWrite = true
        viewModel.retryBlockedSwitch()
        scheduler.advanceUntilIdle()
        assertEquals(AppObfuscation.WEATHER, identity.value)
        assertEquals(DRAFT, savedText)
        assertNull(state().blockedByUnsavedNote)
    }

    @Test
    fun `an explicit discard should switch and leave the saved note`() {
        blockSwitch()

        viewModel.discardNoteAndSwitch()
        scheduler.advanceUntilIdle()

        assertEquals(AppObfuscation.WEATHER, identity.value)
        assertEquals("Saved", savedText)
        assertNull(notes.uiState.value.draft)
        assertNull(state().blockedByUnsavedNote)
    }

    @Test
    fun `cancelling should keep the icon and the draft`() {
        blockSwitch()

        viewModel.cancelBlockedSwitch()
        scheduler.advanceUntilIdle()

        assertEquals(AppObfuscation.NOTES, identity.value)
        assertEquals(DRAFT, notes.uiState.value.editor?.text)
        assertNull(state().blockedByUnsavedNote)
    }

    @Test
    fun `a draft that can be saved should be saved before the switch`() {
        every { repository.setAppObfuscation(any()) } answers
            {
                assertEquals(DRAFT, savedText)
                identity.value = firstArg()
            }
        notes.save(NOTE_ID, DRAFT)

        viewModel.setAppObfuscation(AppObfuscation.WEATHER)
        scheduler.advanceUntilIdle()

        assertEquals(AppObfuscation.WEATHER, identity.value)
    }

    @Test
    fun `without an unsaved note the switch should not touch the notes`() {
        every { database.list() } throws IllegalStateException()

        viewModel.setAppObfuscation(AppObfuscation.WEATHER)
        scheduler.advanceUntilIdle()

        assertEquals(AppObfuscation.WEATHER, identity.value)
        verify(exactly = 0) { database.save(any(), any(), any()) }
        // Only the read when the notes were opened
        verify(exactly = 1) { database.list() }
    }

    private fun editWhileSavingFails() {
        canWrite = false
        notes.save(NOTE_ID, DRAFT)
        scheduler.advanceUntilIdle()
        assertEquals("Saved", savedText)
    }

    private fun blockSwitch() {
        editWhileSavingFails()
        viewModel.setAppObfuscation(AppObfuscation.WEATHER)
        scheduler.advanceUntilIdle()
        assertEquals(AppObfuscation.NOTES, identity.value)
    }

    // The state is only computed while someone looks at it
    private fun CoroutineScope.launchCollect() = launch { viewModel.uiState.collect {} }

    private fun state() = (viewModel.uiState.value as Lc.Content).value

    private companion object {
        const val NOTE_ID = 1L
        const val DRAFT = "Draft"
    }
}
