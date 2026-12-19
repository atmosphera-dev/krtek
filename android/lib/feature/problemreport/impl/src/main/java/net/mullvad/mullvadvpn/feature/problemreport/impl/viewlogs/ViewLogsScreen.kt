package net.mullvad.mullvadvpn.feature.problemreport.impl.viewlogs

import android.content.Context
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.tooling.preview.PreviewParameter
import androidx.compose.ui.unit.LayoutDirection
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.dropUnlessResumed
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.lib.common.Lc
import net.mullvad.mullvadvpn.lib.common.compose.createCopyToClipboardHandle
import net.mullvad.mullvadvpn.lib.common.provider.getLogsShareIntent
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.TopBarIconAction
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateBackIconButton
import net.mullvad.mullvadvpn.lib.ui.component.drawVerticalScrollbar
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadCircularProgressIndicatorMedium
import net.mullvad.mullvadvpn.lib.ui.designsystem.OutlinedPanel
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaScrollbar
import org.koin.androidx.compose.koinViewModel

@Preview("Content|Loading")
@Composable
private fun PreviewViewLogsScreen(
    @PreviewParameter(ViewLogsUiStatePreviewParameterProvider::class)
    state: Lc<Unit, ViewLogsUiState>
) {
    AppTheme { ViewLogsScreen(state = state, onBackClick = {}) }
}

@Composable
fun ViewLogs(navigator: Navigator) {
    val vm = koinViewModel<ViewLogsViewModel>()
    val state by vm.uiState.collectAsStateWithLifecycle()
    ViewLogsScreen(state = state, onBackClick = dropUnlessResumed { navigator.goBack() })
}

@Composable
fun ViewLogsScreen(state: Lc<Unit, ViewLogsUiState>, onBackClick: () -> Unit) {
    val snackbarHostState = remember { SnackbarHostState() }
    val clipboardHandle =
        createCopyToClipboardHandle(snackbarHostState = snackbarHostState, isSensitive = false)
    ScaffoldWithSmallTopBar(
        appBarTitle = stringResource(id = R.string.view_logs_title),
        navigationIcon = {
            NavigateBackIconButton(
                onNavigateBack = onBackClick,
                modifier = Modifier.focusProperties { down = FocusRequester.Cancel },
            )
        },
        actions = {
            val clipboardToastMessage = stringResource(R.string.copied_logs_to_clipboard)
            val scope = rememberCoroutineScope()
            val context = LocalContext.current
            TopBarIconAction(
                icon = Icons.Rounded.ContentCopy,
                contentDescription = stringResource(R.string.copy),
                onClick = {
                    clipboardHandle(state.contentOrNull()?.text().orEmpty(), clipboardToastMessage)
                },
                modifier = Modifier.focusProperties { down = FocusRequester.Cancel },
                enabled = state is Lc.Content,
            )
            TopBarIconAction(
                icon = Icons.Rounded.Share,
                contentDescription = stringResource(R.string.share),
                onClick = {
                    scope.launch { shareText(context, state.contentOrNull()?.text().orEmpty()) }
                },
                modifier = Modifier.focusProperties { down = FocusRequester.Cancel },
                enabled = state is Lc.Content,
            )
        },
        snackbarHostState = snackbarHostState,
    ) { modifier ->
        Content(state, modifier)
    }
}

@Composable
private fun Content(state: Lc<Unit, ViewLogsUiState>, modifier: Modifier) {
    OutlinedPanel(
        modifier =
            modifier
                .fillMaxSize()
                .padding(
                    start = Dimens.sideMarginNew,
                    end = Dimens.sideMarginNew,
                    bottom = Dimens.screenBottomMargin,
                ),
        color = MaterialTheme.colorScheme.surfaceContainer,
    ) {
        when (state) {
            is Lc.Loading -> Loading()
            is Lc.Content -> LogLines(state.value.allLines)
        }
    }
}

@Composable
private fun Loading() {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        MullvadCircularProgressIndicatorMedium()
    }
}

@Composable
private fun LogLines(allLines: List<String>) {
    if (allLines.isEmpty()) {
        Text(
            stringResource(R.string.no_logs_available),
            modifier = Modifier.padding(Dimens.sideMarginNew),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        return
    }
    val listState = rememberLazyListState()
    // Logs are always in English and should be Ltr
    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
        SelectionContainer {
            LazyColumn(
                state = listState,
                modifier =
                    Modifier.fillMaxSize()
                        .drawVerticalScrollbar(
                            listState,
                            MaterialTheme.colorScheme.onSurface.copy(alpha = AlphaScrollbar),
                        )
                        .padding(Dimens.sideMarginNew),
            ) {
                items(allLines) { text ->
                    Text(
                        text = text,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurface,
                    )
                }
            }
        }
    }
}

private fun shareText(context: Context, logContent: String) {
    val shareIntent = context.getLogsShareIntent(logContent)
    context.startActivity(shareIntent)
}
