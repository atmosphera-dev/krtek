package net.mullvad.mullvadvpn.feature.appinfo.impl

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.tooling.preview.PreviewParameter
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.dropUnlessResumed
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.feature.appinfo.api.ChangelogNavKey
import net.mullvad.mullvadvpn.feature.multihopmigration.api.MultihopMigrationNavKey
import net.mullvad.mullvadvpn.feature.problemreport.api.ProblemReportNavKey
import net.mullvad.mullvadvpn.lib.common.Lc
import net.mullvad.mullvadvpn.lib.common.compose.dropUnlessResumed
import net.mullvad.mullvadvpn.lib.common.compose.unlessIsDetail
import net.mullvad.mullvadvpn.lib.model.MultihopMigrationData
import net.mullvad.mullvadvpn.lib.model.SplitFilterMigration
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateBackIconButton
import net.mullvad.mullvadvpn.lib.ui.component.drawVerticalScrollbar
import net.mullvad.mullvadvpn.lib.ui.component.listitem.InfoListItem
import net.mullvad.mullvadvpn.lib.ui.component.listitem.NavigationListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadCircularProgressIndicatorLarge
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.tag.APP_INFO_LIST_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaScrollbar
import org.koin.androidx.compose.koinViewModel

@OptIn(ExperimentalMaterial3Api::class)
@Preview("Loading|Supported|Unsupported")
@Composable
private fun PreviewAppInfoScreen(
    @PreviewParameter(AppInfoUiStatePreviewParameterProvider::class) state: Lc<Unit, AppInfoUiState>
) {
    AppTheme {
        AppInfo(
            state = state,
            onBackClick = {},
            navigateToChangelog = {},
            navigateToReport = {},
            navigateToMultihopMigrationGuide = {},
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AppInfo(navigator: Navigator) {
    val vm = koinViewModel<AppInfoViewModel>()
    val state by vm.uiState.collectAsStateWithLifecycle()

    AppInfo(
        state = state,
        onBackClick = dropUnlessResumed { navigator.goBack() },
        navigateToChangelog = dropUnlessResumed { navigator.navigate(ChangelogNavKey()) },
        navigateToReport = dropUnlessResumed { navigator.navigate(ProblemReportNavKey) },
        navigateToMultihopMigrationGuide =
            dropUnlessResumed { splitFilterMigration ->
                navigator.navigate(
                    MultihopMigrationNavKey(
                        multihopMigrationData =
                            MultihopMigrationData(
                                splitFilterMigration = splitFilterMigration,
                                userBlocked = false,
                            )
                    )
                )
            },
    )
}

@ExperimentalMaterial3Api
@Composable
fun AppInfo(
    state: Lc<Unit, AppInfoUiState>,
    onBackClick: () -> Unit,
    navigateToChangelog: () -> Unit,
    navigateToReport: () -> Unit,
    navigateToMultihopMigrationGuide: (SplitFilterMigration) -> Unit,
) {
    ScaffoldWithSmallTopBar(
        appBarTitle = stringResource(id = R.string.app_info),
        navigationIcon = {
            unlessIsDetail { NavigateBackIconButton(onNavigateBack = onBackClick) }
        },
    ) { modifier ->
        val scrollState = rememberLazyListState()
        LazyColumn(
            state = scrollState,
            horizontalAlignment = Alignment.CenterHorizontally,
            modifier =
                modifier
                    .drawVerticalScrollbar(
                        state = scrollState,
                        color = MaterialTheme.colorScheme.onSurface.copy(alpha = AlphaScrollbar),
                    )
                    .testTag(APP_INFO_LIST_TEST_TAG)
                    .padding(horizontal = Dimens.sideMarginNew),
        ) {
            when (state) {
                is Lc.Loading -> item { Loading() }
                is Lc.Content ->
                    item {
                        AppInfoContent(
                            state = state.value,
                            navigateToChangelog = navigateToChangelog,
                            navigateToReport = navigateToReport,
                            navigateToMultihopMigrationGuide = navigateToMultihopMigrationGuide,
                        )
                    }
            }
        }
    }
}

@Composable
private fun AppInfoContent(
    state: AppInfoUiState,
    navigateToChangelog: () -> Unit,
    navigateToReport: () -> Unit,
    navigateToMultihopMigrationGuide: (SplitFilterMigration) -> Unit,
) {
    ListGroup(modifier = Modifier.padding(bottom = Dimens.smallPadding)) {
        ChangelogRow(navigateToChangelog)
        if (state.splitFilterMigration != null) {
            MultihopMigrationRow(
                showMigrationGuideNotificationDot = state.showMigrationGuideNotificationDot,
                onClick = { navigateToMultihopMigrationGuide(state.splitFilterMigration) },
            )
        }
        AppVersionRow(state)
        NavigationListItem(
            title = stringResource(R.string.report_a_problem),
            onClick = navigateToReport,
            position = Position.Middle,
        )
    }
}

@Composable
private fun AppVersionRow(state: AppInfoUiState) {
    InfoListItem(
        position = Position.Middle,
        content = {
            Column {
                Text(
                    stringResource(R.string.version),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    state.version.currentVersion,
                    style =
                        MaterialTheme.typography.bodyMedium.copy(textDirection = TextDirection.Ltr),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        },
    )
}

@Composable
private fun ChangelogRow(navigateToChangelog: () -> Unit) {
    NavigationListItem(
        title = stringResource(R.string.changelog_title),
        onClick = navigateToChangelog,
        position = Position.Middle,
    )
}

@Composable
private fun MultihopMigrationRow(showMigrationGuideNotificationDot: Boolean, onClick: () -> Unit) {
    NavigationListItem(
        title = stringResource(R.string.migrated_settings),
        onClick = onClick,
        position = Position.Middle,
        showNotificationDot = showMigrationGuideNotificationDot,
    )
}

@Composable
private fun Loading() {
    MullvadCircularProgressIndicatorLarge()
}
