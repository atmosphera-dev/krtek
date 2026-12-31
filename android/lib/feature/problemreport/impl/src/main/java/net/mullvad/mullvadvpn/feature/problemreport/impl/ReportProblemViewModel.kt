package net.mullvad.mullvadvpn.feature.problemreport.impl

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.WhileSubscribed
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.lib.common.constant.VIEW_MODEL_STOP_TIMEOUT
import net.mullvad.mullvadvpn.lib.common.util.KrtekGitHub
import net.mullvad.mullvadvpn.lib.repository.ProblemReportRepository

data class ReportProblemUiState(
    val fallbackUrl: String? = null,
    val logCollectingState: LogCollectingState = LogCollectingState.Loading,
)

sealed interface LogCollectingState {
    data object Loading : LogCollectingState

    data object Success : LogCollectingState

    data object Failed : LogCollectingState
}

sealed interface ReportProblemSideEffect {
    data class OpenIssues(val url: String) : ReportProblemSideEffect
}

class ReportProblemViewModel(private val problemReportRepository: ProblemReportRepository) :
    ViewModel() {
    private val fallbackUrl = MutableStateFlow<String?>(null)
    private val logCollectingState =
        MutableStateFlow<LogCollectingState>(LogCollectingState.Loading)

    val uiState =
        combine(fallbackUrl, logCollectingState, ::ReportProblemUiState)
            .stateIn(
                viewModelScope,
                SharingStarted.WhileSubscribed(VIEW_MODEL_STOP_TIMEOUT),
                ReportProblemUiState(),
            )

    private val _uiSideEffect = Channel<ReportProblemSideEffect>(Channel.BUFFERED)
    val uiSideEffect = _uiSideEffect.receiveAsFlow()

    init {
        viewModelScope.launch {
            logCollectingState.emit(
                if (problemReportRepository.collectLogs()) LogCollectingState.Success
                else LogCollectingState.Failed
            )
        }
    }

    fun openIssues() {
        fallbackUrl.value = null
        viewModelScope.launch {
            // Only the address of the list: nothing about the user or the device goes along.
            _uiSideEffect.send(ReportProblemSideEffect.OpenIssues(KrtekGitHub.ISSUES_URL))
        }
    }

    fun onBrowserUnavailable(url: String) {
        fallbackUrl.value = url
    }

    override fun onCleared() {
        problemReportRepository.deleteLogs()
    }
}
