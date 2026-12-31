package net.mullvad.mullvadvpn.feature.problemreport.impl

import androidx.compose.ui.tooling.preview.PreviewParameterProvider

class ReportProblemUiStatePreviewParameterProvider :
    PreviewParameterProvider<ReportProblemUiState> {
    override val values: Sequence<ReportProblemUiState>
        get() =
            sequenceOf(
                ReportProblemUiState(),
                ReportProblemUiState(logCollectingState = LogCollectingState.Success),
                ReportProblemUiState(logCollectingState = LogCollectingState.Failed),
                ReportProblemUiState(
                    fallbackUrl = "https://example.test/issues",
                    logCollectingState = LogCollectingState.Success,
                ),
            )
}
