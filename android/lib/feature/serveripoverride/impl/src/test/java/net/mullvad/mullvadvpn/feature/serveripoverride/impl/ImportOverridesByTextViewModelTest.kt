package net.mullvad.mullvadvpn.feature.serveripoverride.impl

import androidx.lifecycle.viewModelScope
import app.cash.turbine.test
import arrow.core.left
import arrow.core.right
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.mockk
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.feature.serveripoverride.impl.importbytext.ImportOverridesByTextViewModel
import net.mullvad.mullvadvpn.lib.common.test.TestCoroutineRule
import net.mullvad.mullvadvpn.lib.model.SettingsPatchError
import net.mullvad.mullvadvpn.lib.repository.RelayOverridesRepository
import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.ExtendWith

@OptIn(ExperimentalCoroutinesApi::class)
@ExtendWith(TestCoroutineRule::class)
class ImportOverridesByTextViewModelTest {
    private val repository: RelayOverridesRepository = mockk()
    private val viewModel = ImportOverridesByTextViewModel(repository)

    @AfterEach
    fun cancel() {
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun `ensure import text invokes repository`() = runTest {
        val text = "{}"
        coEvery { repository.applySettingsPatch(text) } returns Unit.right()
        viewModel.updateText(text)
        viewModel.importText()
        runCurrent()
        coVerify(exactly = 1) { repository.applySettingsPatch(text) }
    }

    @Test
    fun `blank text should never reach the repository`() = runTest {
        viewModel.updateText("  ")
        viewModel.importText()
        runCurrent()
        assertFalse(viewModel.uiState.value.busy)
        coVerify(exactly = 0) { repository.applySettingsPatch(any()) }
    }

    @Test
    fun `when import is finished we should get side effect`() = runTest {
        val invalid = "invalid JSON"
        val corrected = "{}"
        val finishFirstImport = CompletableDeferred<Unit>()
        coEvery { repository.applySettingsPatch(invalid) } coAnswers
            {
                finishFirstImport.await()
                SettingsPatchError.ParsePatch.left()
            }
        coEvery { repository.applySettingsPatch(corrected) } returns Unit.right()

        viewModel.uiSideEffect.test {
            viewModel.updateText(invalid)
            viewModel.importText()
            assertTrue(viewModel.uiState.value.busy)
            viewModel.importText()
            finishFirstImport.complete(Unit)
            assertEquals(SettingsPatchError.ParsePatch, awaitItem())
            assertFalse(viewModel.uiState.value.busy)
            assertEquals(invalid, viewModel.uiState.value.text)
            viewModel.updateText(corrected)
            viewModel.importText()
            assertNull(awaitItem())
            assertTrue(viewModel.uiState.value.busy)
            coVerify(exactly = 1) { repository.applySettingsPatch(invalid) }
            coVerify(exactly = 1) { repository.applySettingsPatch(corrected) }
        }
    }
}
