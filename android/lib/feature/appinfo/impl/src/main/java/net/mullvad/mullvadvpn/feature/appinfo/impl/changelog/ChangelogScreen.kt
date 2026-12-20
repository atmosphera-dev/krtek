package net.mullvad.mullvadvpn.feature.appinfo.impl.changelog

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.LayoutDirection
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.dropUnlessResumed
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.feature.appinfo.api.ChangelogNavKey
import net.mullvad.mullvadvpn.feature.appinfo.impl.R
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateBackIconButton
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateCloseIconButton
import net.mullvad.mullvadvpn.lib.ui.component.drawVerticalScrollbar
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.OutlinedPanel
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.SectionHeading
import net.mullvad.mullvadvpn.lib.ui.resource.R as CommonR
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaScrollbar
import org.koin.androidx.compose.koinViewModel
import org.koin.core.parameter.parametersOf

private const val MAX_CHANGELOG_TITLE_LENGTH = 40

internal data class ChangelogEntry(val title: String?, val body: String)

internal fun parseChangelogEntry(raw: String): ChangelogEntry {
    val separator = raw.indexOf(": ")
    if (separator < 0) return ChangelogEntry(null, raw)

    val title = raw.substring(0, separator).trim()
    val body = raw.substring(separator + 2).trim()
    return if (
        title.isNotEmpty() &&
            title.length <= MAX_CHANGELOG_TITLE_LENGTH &&
            title.none { it in ":\r\n" } &&
            body.isNotEmpty()
    ) {
        ChangelogEntry(title, body)
    } else {
        ChangelogEntry(null, raw)
    }
}

@Composable
fun Changelog(navArgs: ChangelogNavKey, navigator: Navigator) {
    val viewModel = koinViewModel<ChangelogViewModel> { parametersOf(navArgs) }

    val uiState = viewModel.uiState.collectAsStateWithLifecycle()

    LaunchedEffect(Unit) { viewModel.dismissChangelogNotification() }

    ChangelogScreen(state = uiState.value, onBackClick = dropUnlessResumed { navigator.goBack() })
}

@Composable
fun ChangelogScreen(state: ChangelogUiState, onBackClick: () -> Unit) {

    ScaffoldWithSmallTopBar(
        appBarTitle = stringResource(id = CommonR.string.changelog_title),
        navigationIcon = {
            if (state.isModal) {
                NavigateCloseIconButton(onBackClick)
            } else {
                NavigateBackIconButton(onNavigateBack = onBackClick)
            }
        },
    ) { modifier ->
        Column(modifier = modifier.padding(horizontal = Dimens.mediumPadding)) {
            val scrollState = rememberScrollState()
            Column(
                Modifier.weight(1f)
                    .fillMaxWidth()
                    .drawVerticalScrollbar(
                        scrollState,
                        MaterialTheme.colorScheme.onSurface.copy(alpha = AlphaScrollbar),
                    )
                    .verticalScroll(scrollState),
                verticalArrangement = Arrangement.spacedBy(Dimens.mediumPadding),
            ) {
                SectionHeading(stringResource(R.string.changelog_version_heading, state.version))

                if (state.changes.isEmpty()) {
                    OutlinedPanel(Modifier.fillMaxWidth()) {
                        Text(
                            text = stringResource(CommonR.string.changelog_empty),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(Dimens.mediumPadding),
                        )
                    }
                } else {
                    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
                        ListGroup {
                            state.changes.forEach { ChangeListItem(parseChangelogEntry(it)) }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ChangeListItem(entry: ChangelogEntry) {
    MullvadListItem(modifier = Modifier.fillMaxWidth(), position = Position.Middle) {
        Column(
            modifier =
                Modifier.padding(
                    top = Dimens.smallPadding,
                    end = Dimens.mediumPadding,
                    bottom = Dimens.smallPadding,
                ),
            verticalArrangement = Arrangement.spacedBy(Dimens.tinyPadding),
        ) {
            if (entry.title != null) {
                Text(
                    text = entry.title,
                    style = MaterialTheme.typography.titleMedium,
                    color = MaterialTheme.colorScheme.onSurface,
                )
                Text(
                    text = entry.body,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            } else {
                Text(
                    text = entry.body,
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurface,
                )
            }
        }
    }
}

@Preview
@Composable
private fun PreviewChangelogDialogWithSingleShortItem() {
    AppTheme {
        ChangelogScreen(
            state = ChangelogUiState(changes = listOf("Item 1"), version = "1111.1"),
            onBackClick = {},
        )
    }
}

@Preview
@Composable
private fun PreviewChangelogDialogWithTwoLongItems() {
    val longPreviewText =
        "This is a sample changelog item of a Compose Preview visualization. " +
            "The purpose of this specific sample text is to visualize a long text that will result " +
            "in multiple lines in the changelog dialog."

    AppTheme {
        ChangelogScreen(
            state =
                ChangelogUiState(
                    changes = listOf("Network tools: $longPreviewText", longPreviewText),
                    version = "1111.1",
                ),
            onBackClick = {},
        )
    }
}

@Preview
@Composable
private fun PreviewChangelogDialogWithTenShortItems() {
    AppTheme {
        ChangelogScreen(
            state =
                ChangelogUiState(
                    changes =
                        listOf(
                            "Item 1",
                            "Item 2",
                            "Item 3",
                            "Item 4",
                            "Item 5",
                            "Item 6",
                            "Item 7",
                            "Item 8",
                            "Item 9",
                            "Item 10",
                        ),
                    version = "1111.1",
                ),
            onBackClick = {},
        )
    }
}
