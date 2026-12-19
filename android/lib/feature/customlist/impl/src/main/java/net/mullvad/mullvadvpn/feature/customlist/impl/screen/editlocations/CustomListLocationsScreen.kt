package net.mullvad.mullvadvpn.feature.customlist.impl.screen.editlocations

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.tooling.preview.PreviewParameter
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.dropUnlessResumed
import net.mullvad.mullvadvpn.core.LocalResultStore
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.feature.customlist.api.DiscardCustomListChangesConfirmedNavResult
import net.mullvad.mullvadvpn.feature.customlist.api.DiscardCustomListChangesNavKey
import net.mullvad.mullvadvpn.feature.customlist.api.EditCustomListLocationsNavKey
import net.mullvad.mullvadvpn.feature.customlist.api.EditCustomListNavResult
import net.mullvad.mullvadvpn.feature.customlist.impl.screen.lists.ContentType
import net.mullvad.mullvadvpn.lib.common.Lce
import net.mullvad.mullvadvpn.lib.common.compose.CollectSideEffectWithLifecycle
import net.mullvad.mullvadvpn.lib.common.compose.animateScrollAndCentralizeItem
import net.mullvad.mullvadvpn.lib.model.RelayItem
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.SearchField
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateBackIconButton
import net.mullvad.mullvadvpn.lib.ui.component.drawVerticalScrollbar
import net.mullvad.mullvadvpn.lib.ui.component.relaylist.CheckableRelayListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadCircularProgressIndicatorLarge
import net.mullvad.mullvadvpn.lib.ui.designsystem.TopBarTextAction
import net.mullvad.mullvadvpn.lib.ui.designsystem.listGroup
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.tag.CUSTOM_LIST_LOCATIONS_SEARCH_INPUT_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.SAVE_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaScrollbar
import org.koin.androidx.compose.koinViewModel
import org.koin.core.parameter.parametersOf

@Preview("Content|Empty|Loading")
@Composable
private fun PreviewCustomListLocationScreen(
    @PreviewParameter(CustomListLocationUiStatePreviewParameterProvider::class)
    state: CustomListLocationsUiState
) {
    AppTheme {
        CustomListLocationsScreen(
            state = state,
            onSearchTermInput = {},
            onSaveClick = {},
            onRelaySelectionClick = { _, _ -> },
            onExpand = { _, _ -> },
            onBackClick = {},
        )
    }
}

@Composable
fun CustomListLocations(navArgs: EditCustomListLocationsNavKey, navigator: Navigator) {
    val customListsViewModel = koinViewModel<CustomListLocationsViewModel> { parametersOf(navArgs) }

    LocalResultStore.current.consumeResult<DiscardCustomListChangesConfirmedNavResult> {
        navigator.goBack()
    }

    CollectSideEffectWithLifecycle(customListsViewModel.uiSideEffect) { sideEffect ->
        when (sideEffect) {
            is CustomListLocationsSideEffect.ReturnWithResultData ->
                navigator.goBack(result = EditCustomListNavResult(sideEffect.result))
        }
    }

    val state by customListsViewModel.uiState.collectAsStateWithLifecycle()
    CustomListLocationsScreen(
        state = state,
        onSearchTermInput = customListsViewModel::onSearchTermInput,
        onSaveClick = customListsViewModel::save,
        onRelaySelectionClick = customListsViewModel::onRelaySelectionClick,
        onExpand = customListsViewModel::onExpand,
        onBackClick =
            dropUnlessResumed {
                if (state.content.contentOrNull()?.hasUnsavedChanges == true) {
                    navigator.navigate(DiscardCustomListChangesNavKey)
                } else {
                    navigator.goBack()
                }
            },
    )
}

@Composable
fun CustomListLocationsScreen(
    state: CustomListLocationsUiState,
    onSearchTermInput: (String) -> Unit,
    onSaveClick: () -> Unit,
    onRelaySelectionClick: (RelayItem.Location, selected: Boolean) -> Unit,
    onExpand: (RelayItem.Location, selected: Boolean) -> Unit,
    onBackClick: () -> Unit,
) {
    BackHandler(onBack = onBackClick)
    val keyboard = LocalSoftwareKeyboardController.current
    var query by rememberSaveable {
        mutableStateOf(state.content.contentOrNull()?.searchTerm.orEmpty())
    }

    ScaffoldWithSmallTopBar(
        appBarTitle =
            stringResource(
                if (state.newList) {
                    R.string.add_locations
                } else {
                    R.string.edit_locations
                }
            ),
        navigationIcon = { NavigateBackIconButton(onNavigateBack = onBackClick) },
        actions = {
            TopBarTextAction(
                text = stringResource(R.string.save),
                enabled = state.content.contentOrNull()?.saveEnabled == true,
                onClick = onSaveClick,
                modifier = Modifier.testTag(SAVE_BUTTON_TEST_TAG),
            )
        },
    ) { modifier ->
        Column(modifier = modifier) {
            SearchField(
                query = query,
                placeholder = stringResource(R.string.search_locations),
                modifier =
                    Modifier.padding(horizontal = Dimens.sideMarginNew)
                        .testTag(CUSTOM_LIST_LOCATIONS_SEARCH_INPUT_TEST_TAG),
                onChange = {
                    query = it
                    onSearchTermInput(it)
                },
                onSearch = { keyboard?.hide() },
            )
            Spacer(modifier = Modifier.height(Dimens.sideMarginNew))
            val lazyListState = rememberLazyListState()

            LazyColumn(
                horizontalAlignment = Alignment.CenterHorizontally,
                modifier =
                    Modifier.drawVerticalScrollbar(
                            state = lazyListState,
                            color =
                                MaterialTheme.colorScheme.onSurface.copy(alpha = AlphaScrollbar),
                        )
                        .padding(horizontal = Dimens.sideMarginNew)
                        .fillMaxSize(),
                state = lazyListState,
            ) {
                when (state.content) {
                    is Lce.Loading -> {
                        loading()
                    }

                    is Lce.Error -> {
                        empty()
                    }

                    is Lce.Content -> {
                        content(
                            uiState = state.content.value,
                            onRelaySelectedChanged = onRelaySelectionClick,
                            onExpand = onExpand,
                        )
                    }
                }
            }

            if (state.content is Lce.Content && !state.newList) {
                val firstChecked = state.content.value.locations.indexOfFirst { it.checked }
                LaunchedEffect(Unit) {
                    if (firstChecked != -1) {
                        lazyListState.scrollToItem(firstChecked)
                        lazyListState.animateScrollAndCentralizeItem(firstChecked)
                    }
                }
            }
        }
    }
}

private fun LazyListScope.loading() {
    item(key = ContentKey.PROGRESS, contentType = ContentType.PROGRESS) {
        MullvadCircularProgressIndicatorLarge()
    }
}

private fun LazyListScope.empty() {
    item(key = ContentKey.EMPTY, contentType = ContentType.EMPTY_TEXT) { EmptyRelayListText() }
}

private fun LazyListScope.content(
    uiState: CustomListLocationsData,
    onExpand: (RelayItem.Location, expand: Boolean) -> Unit,
    onRelaySelectedChanged: (RelayItem.Location, selected: Boolean) -> Unit,
) {
    if (uiState.locations.isEmpty()) {
        item(key = ContentKey.EMPTY, contentType = ContentType.EMPTY_TEXT) {
            LocationsEmptyText()
        }
    } else {
        listGroup(
            sectionKey = "locations",
            rows = uiState.locations,
            key = { it.item.id.toString() },
            contentType = { ContentType.ITEM },
        ) { listItem ->
            CheckableRelayListItem(
                item = listItem,
                onRelayCheckedChange = { isChecked ->
                    onRelaySelectedChanged(listItem.item, isChecked)
                },
                onExpand = { expand -> onExpand(listItem.item, expand) },
            )
        }
    }
}

@Composable
private fun LocationsEmptyText() {
    Text(
        text = stringResource(R.string.no_locations_found),
        style = MaterialTheme.typography.bodyMedium,
        textAlign = TextAlign.Center,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier.padding(Dimens.cellVerticalSpacing),
    )
}
