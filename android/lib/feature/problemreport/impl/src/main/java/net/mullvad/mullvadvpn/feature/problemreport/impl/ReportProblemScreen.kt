package net.mullvad.mullvadvpn.feature.problemreport.impl

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Error
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.tooling.preview.PreviewParameter
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.dropUnlessResumed
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.feature.problemreport.api.ViewLogsNavKey
import net.mullvad.mullvadvpn.lib.common.compose.CollectSideEffectWithLifecycle
import net.mullvad.mullvadvpn.lib.common.compose.safeOpenUri
import net.mullvad.mullvadvpn.lib.common.compose.unlessIsDetail
import net.mullvad.mullvadvpn.lib.ui.component.CopyableLink
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateBackIconButton
import net.mullvad.mullvadvpn.lib.ui.component.drawVerticalScrollbar
import net.mullvad.mullvadvpn.lib.ui.designsystem.OutlinedPanel
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.VariantButton
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaScrollbar
import net.mullvad.mullvadvpn.lib.ui.theme.color.PaletteTokens
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive
import net.mullvad.mullvadvpn.lib.ui.theme.color.warning
import org.koin.androidx.compose.koinViewModel

private const val WARNING_FILL_ALPHA = 0.12f
private const val WARNING_EDGE_ALPHA = 0.3f

@Preview("Loading|Ready|LogsUnavailable|BrowserUnavailable")
@Composable
private fun PreviewReportProblemScreen(
    @PreviewParameter(ReportProblemUiStatePreviewParameterProvider::class)
    state: ReportProblemUiState
) {
    AppTheme {
        ReportProblemScreen(
            state = state,
            onOpenIssues = {},
            onNavigateToViewLogs = {},
            onBackClick = {},
        )
    }
}

@Composable
fun ReportProblem(navigator: Navigator) {
    val vm = koinViewModel<ReportProblemViewModel>()
    val state by vm.uiState.collectAsStateWithLifecycle()
    val uriHandler = LocalUriHandler.current

    CollectSideEffectWithLifecycle(vm.uiSideEffect) { sideEffect ->
        when (sideEffect) {
            is ReportProblemSideEffect.OpenIssues ->
                uriHandler.safeOpenUri(sideEffect.url).onLeft {
                    vm.onBrowserUnavailable(sideEffect.url)
                }
        }
    }

    ReportProblemScreen(
        state = state,
        onOpenIssues = vm::openIssues,
        onNavigateToViewLogs = dropUnlessResumed { navigator.navigate(ViewLogsNavKey) },
        onBackClick = dropUnlessResumed { navigator.goBack() },
    )
}

@Composable
fun ReportProblemScreen(
    state: ReportProblemUiState,
    onOpenIssues: () -> Unit,
    onNavigateToViewLogs: () -> Unit,
    onBackClick: () -> Unit,
) {
    ScaffoldWithSmallTopBar(
        appBarTitle = stringResource(id = R.string.report_a_problem),
        navigationIcon = {
            unlessIsDetail { NavigateBackIconButton(onNavigateBack = onBackClick) }
        },
    ) { modifier ->
        val scrollState = rememberScrollState()
        Column(
            modifier =
                modifier
                    .drawVerticalScrollbar(
                        state = scrollState,
                        color = MaterialTheme.colorScheme.onSurface.copy(alpha = AlphaScrollbar),
                    )
                    .verticalScroll(state = scrollState)
                    .padding(
                        start = Dimens.sideMarginNew,
                        end = Dimens.sideMarginNew,
                        bottom = Dimens.screenBottomMargin,
                    ),
            verticalArrangement = Arrangement.spacedBy(Dimens.groupSpacing),
        ) {
            PublicIssuesWarning()
            VariantButton(
                onClick = onOpenIssues,
                text = stringResource(R.string.open_krtek_issues),
                maxLines = Int.MAX_VALUE,
                icon = {
                    Icon(
                        imageVector = Icons.AutoMirrored.Rounded.OpenInNew,
                        contentDescription = null,
                    )
                },
            )
            state.fallbackUrl?.let { CopyableLink(url = it) }
            HorizontalDivider(
                modifier = Modifier.padding(vertical = Dimens.smallPadding),
                color = PaletteTokens.MenuEdge,
            )
            LogsNote()
            ViewLogsButton(state.logCollectingState, onNavigateToViewLogs)
        }
    }
}

@Composable
private fun PublicIssuesWarning() {
    val warning = MaterialTheme.colorScheme.warning
    OutlinedPanel(
        modifier = Modifier.fillMaxWidth(),
        color =
            warning
                .copy(alpha = WARNING_FILL_ALPHA)
                .compositeOver(MaterialTheme.colorScheme.surface),
        contentColor = MaterialTheme.colorScheme.onSurface,
        border = BorderStroke(Dimens.thinBorderWidth, warning.copy(alpha = WARNING_EDGE_ALPHA)),
    ) {
        IconAndText(
            icon = Icons.Rounded.Error,
            tint = warning,
            modifier = Modifier.padding(Dimens.sideMarginNew),
        ) {
            Text(
                text = stringResource(R.string.github_issues_are_public),
                style = MaterialTheme.typography.titleSmall,
                modifier = Modifier.semantics { heading() },
            )
            Text(
                text = stringResource(R.string.never_include_account_number),
                color = warning,
                style = MaterialTheme.typography.titleMedium,
            )
        }
    }
}

@Composable
private fun LogsNote() {
    IconAndText(
        icon = Icons.Rounded.Description,
        tint = MaterialTheme.colorScheme.positive,
        modifier = Modifier.padding(horizontal = Dimens.sideMarginNew),
    ) {
        Text(
            text =
                boldFirstSentence(
                    text = stringResource(R.string.dont_post_logs),
                    style =
                        SpanStyle(
                            color = MaterialTheme.colorScheme.onSurface,
                            fontWeight = FontWeight.Bold,
                        ),
                    locale = LocalConfiguration.current.locales[0],
                ),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodyLarge,
        )
    }
}

@Composable
private fun ViewLogsButton(logs: LogCollectingState, onClick: () -> Unit) {
    if (logs == LogCollectingState.Failed) {
        Text(
            text = stringResource(R.string.logs_not_collected),
            modifier = Modifier.padding(horizontal = Dimens.sideMarginNew),
            color = MaterialTheme.colorScheme.warning,
            style = MaterialTheme.typography.bodyLarge,
        )
    } else {
        PrimaryButton(
            onClick = onClick,
            text = stringResource(R.string.view_logs),
            isLoading = logs == LogCollectingState.Loading,
        )
    }
}

@Composable
private fun IconAndText(
    icon: ImageVector,
    tint: Color,
    modifier: Modifier = Modifier,
    text: @Composable () -> Unit,
) {
    Row(
        modifier = modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
    ) {
        Icon(imageVector = icon, contentDescription = null, tint = tint)
        Column(verticalArrangement = Arrangement.spacedBy(Dimens.tinyPadding)) { text() }
    }
}
