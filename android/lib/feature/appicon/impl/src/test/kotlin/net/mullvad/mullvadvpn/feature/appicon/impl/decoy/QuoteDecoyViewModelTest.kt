package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import java.io.File
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.lib.common.test.TestCoroutineRule
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNotEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.ExtendWith
import org.junit.jupiter.api.io.TempDir

@OptIn(ExperimentalCoroutinesApi::class)
@ExtendWith(TestCoroutineRule::class)
class QuoteDecoyViewModelTest {
    @TempDir lateinit var directory: File

    @Test
    fun `previous and next should change the quote on the first day the app is opened`() = runTest {
        val viewModel = viewModel("One\n\nTwo\n\nThree")
        viewModel.loadToday()
        val today = checkNotNull(viewModel.selected)
        assertTrue(viewModel.uiState.value.hasPrevious)
        assertFalse(viewModel.uiState.value.hasNext)

        viewModel.browse(-1)
        val yesterday = checkNotNull(viewModel.selected)
        assertEquals(today.date.minusDays(1), yesterday.date)
        assertNotEquals(today.quote, yesterday.quote)

        viewModel.browse(-1)
        val earlier = checkNotNull(viewModel.selected)
        assertEquals(today.date.minusDays(2), earlier.date)
        assertNotEquals(yesterday.quote, earlier.quote)

        viewModel.browse(1)
        assertEquals(yesterday, viewModel.selected)
        viewModel.browse(1)
        assertEquals(today, viewModel.selected)
        assertFalse(viewModel.uiState.value.hasNext)
        viewModel.browse(1)
        assertEquals(today, viewModel.selected)
    }

    @Test
    fun `browsed days should keep their quotes and reopening should show today`() = runTest {
        val first = viewModel("One\n\nTwo\n\nThree")
        first.loadToday()
        val today = first.selected
        first.browse(-1)
        val yesterday = first.selected

        first.loadToday()
        assertEquals(today, first.selected)

        val reopened = viewModel("Must not reseed")
        reopened.loadToday()
        assertEquals(today, reopened.selected)
        reopened.browse(-1)
        assertEquals(yesterday, reopened.selected)
    }

    @Test
    fun `previous should be off when no quote is left to pick`() = runTest {
        val viewModel = viewModel("Only")
        viewModel.loadToday()
        val today = checkNotNull(viewModel.selected)
        QuoteStore(directory) { error("Already seeded") }.save("")

        viewModel.loadToday()
        assertEquals(today, viewModel.selected)
        assertFalse(viewModel.uiState.value.hasPrevious)
        viewModel.browse(-1)
        assertEquals(today, viewModel.selected)
    }

    @Test
    fun `buttons should be off when there are no quotes`() = runTest {
        val viewModel = viewModel("")
        viewModel.loadToday()
        assertNull(viewModel.selected)
        assertFalse(viewModel.uiState.value.hasPrevious)
        assertFalse(viewModel.uiState.value.hasNext)
    }

    @Test
    fun `a failed pick should report the error and the next tap should retry it`() = runTest {
        val viewModel = viewModel("One\n\nTwo")
        viewModel.loadToday()
        val today = checkNotNull(viewModel.selected).date
        val quotes = File(directory, QUOTE_FILE)
        val saved = quotes.readBytes()
        quotes.writeBytes(byteArrayOf(0xc3.toByte()))

        viewModel.browse(-1)
        assertTrue(viewModel.uiState.value.error)
        assertTrue(viewModel.uiState.value.hasPrevious)

        quotes.writeBytes(saved)
        viewModel.browse(-1)
        assertFalse(viewModel.uiState.value.error)
        assertEquals(today.minusDays(1), viewModel.selected?.date)
    }

    private val QuoteDecoyViewModel.selected: DailyQuote?
        get() = uiState.value.selected

    private fun TestScope.viewModel(initialQuotes: String) =
        QuoteDecoyViewModel(
            QuoteStore(directory) { initialQuotes },
            QuoteHistoryStore(directory),
            UnconfinedTestDispatcher(testScheduler),
        )
}
