package net.mullvad.mullvadvpn.feature.problemreport.impl

import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.viewModelScope
import app.cash.turbine.test
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.mockk
import io.mockk.verify
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.lib.common.test.TestCoroutineRule
import net.mullvad.mullvadvpn.lib.repository.ProblemReportRepository
import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.ExtendWith

@OptIn(ExperimentalCoroutinesApi::class)
@ExtendWith(TestCoroutineRule::class)
class ReportProblemViewModelTest {
    private val repository = mockk<ProblemReportRepository>(relaxUnitFun = true)
    private val issuesUrl = "https://github.com/atmosphera-dev/krtek/issues"
    private lateinit var viewModel: ReportProblemViewModel

    @BeforeEach
    fun setup() {
        coEvery { repository.collectLogs() } returns true
        viewModel = ReportProblemViewModel(repository)
    }

    @AfterEach
    fun tearDown() {
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun `successful log collection should enable viewing logs`() = runTest {
        viewModel.uiState.test {
            assertEquals(LogCollectingState.Success, awaitItem().logCollectingState)
        }
        coVerify(exactly = 1) { repository.collectLogs() }
    }

    @Test
    fun `pending collection should stay loading while the issues can still be opened`() = runTest {
        viewModel.viewModelScope.cancel()
        val collected = CompletableDeferred<Boolean>()
        coEvery { repository.collectLogs() } coAnswers { collected.await() }
        viewModel = ReportProblemViewModel(repository)
        viewModel.uiState.test {
            assertEquals(LogCollectingState.Loading, awaitItem().logCollectingState)
            assertIssuesOpen()
            collected.complete(true)
            runCurrent()
            assertEquals(LogCollectingState.Success, expectMostRecentItem().logCollectingState)
        }
    }

    @Test
    fun `failed log collection should not prevent opening the issues`() = runTest {
        viewModel.viewModelScope.cancel()
        coEvery { repository.collectLogs() } returns false
        viewModel = ReportProblemViewModel(repository)
        viewModel.uiState.test {
            assertEquals(LogCollectingState.Failed, awaitItem().logCollectingState)
            assertIssuesOpen()
        }
    }

    @Test
    fun `opening the issues should send only their address and never read the logs`() = runTest {
        assertIssuesOpen()
        coVerify(exactly = 0) { repository.readLogs() }
    }

    @Test
    fun `unavailable browser should show the address and a retry should clear it`() = runTest {
        viewModel.uiState.test {
            assertNull(awaitItem().fallbackUrl)
            viewModel.onBrowserUnavailable(issuesUrl)
            assertEquals(issuesUrl, awaitItem().fallbackUrl)
            viewModel.openIssues()
            assertNull(awaitItem().fallbackUrl)
        }
    }

    @Test
    fun `leaving the screen should delete collected logs`() {
        val store = ViewModelStore()
        store.put("report", viewModel)
        verify(exactly = 0) { repository.deleteLogs() }
        store.clear()
        verify(exactly = 1) { repository.deleteLogs() }
    }

    private suspend fun assertIssuesOpen() =
        viewModel.uiSideEffect.test {
            viewModel.openIssues()
            assertEquals(ReportProblemSideEffect.OpenIssues(issuesUrl), awaitItem())
        }
}
