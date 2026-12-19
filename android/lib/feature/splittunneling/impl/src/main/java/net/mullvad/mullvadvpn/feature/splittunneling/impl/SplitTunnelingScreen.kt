package net.mullvad.mullvadvpn.feature.splittunneling.impl

import android.content.pm.PackageManager
import android.graphics.drawable.Drawable
import androidx.compose.animation.AnimatedVisibilityScope
import androidx.compose.animation.SharedTransitionScope
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.retain.retain
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.tooling.preview.PreviewParameter
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.dropUnlessResumed
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.feature.splittunneling.api.SearchSplitTunnelingNavKey
import net.mullvad.mullvadvpn.feature.splittunneling.impl.extensions.hasValidSize
import net.mullvad.mullvadvpn.feature.splittunneling.impl.extensions.isBelowMaxByteSize
import net.mullvad.mullvadvpn.lib.common.Lc
import net.mullvad.mullvadvpn.lib.common.compose.unlessIsDetail
import net.mullvad.mullvadvpn.lib.model.FeatureIndicator
import net.mullvad.mullvadvpn.lib.model.PackageName
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateBackIconButton
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateCloseIconButton
import net.mullvad.mullvadvpn.lib.ui.component.button.SearchButton
import net.mullvad.mullvadvpn.lib.ui.component.drawVerticalScrollbar
import net.mullvad.mullvadvpn.lib.ui.component.listitem.IconState
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SplitTunnelingListItem
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SwitchListItem
import net.mullvad.mullvadvpn.lib.ui.component.text.ScreenDescription
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListHeader
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadCircularProgressIndicatorLarge
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.listGroup
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaDisabled
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaScrollbar
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaVisible
import net.mullvad.mullvadvpn.lib.ui.util.visible
import org.koin.androidx.compose.koinViewModel
import org.koin.core.parameter.parametersOf

@Preview("ShowAppList|Loading")
@Composable
private fun PreviewSplitTunnelingScreen(
    @PreviewParameter(SplitTunnelingUiStatePreviewParameterProvider::class)
    state: Lc<Loading, SplitTunnelingUiState>
) {
    AppTheme {
        SplitTunnelingScreen(
            state = state,
            onEnableSplitTunneling = {},
            onShowSystemAppsClick = {},
            onExcludeAppClick = {},
            onIncludeAppClick = {},
            onBackClick = {},
            navigateToSearch = {},
            onResolveIcon = { null },
        )
    }
}

@Composable
fun SharedTransitionScope.SplitTunneling(
    isModal: Boolean,
    navigator: Navigator,
    animatedVisibilityScope: AnimatedVisibilityScope,
) {
    val viewModel = koinViewModel<SplitTunnelingViewModel> { parametersOf(isModal) }
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val packageManager = remember(context) { context.packageManager }

    SplitTunnelingScreen(
        state = state,
        modifier =
            Modifier.sharedBounds(
                rememberSharedContentState(key = FeatureIndicator.SPLIT_TUNNELING),
                animatedVisibilityScope = animatedVisibilityScope,
            ),
        onEnableSplitTunneling = viewModel::onEnableSplitTunneling,
        onShowSystemAppsClick = viewModel::onShowSystemAppsClick,
        onExcludeAppClick = viewModel::onExcludeAppClick,
        onIncludeAppClick = viewModel::onIncludeAppClick,
        onBackClick = dropUnlessResumed { navigator.goBack() },
        navigateToSearch = dropUnlessResumed { navigator.navigate(SearchSplitTunnelingNavKey) },
        onResolveIcon = { packageName -> packageManager.getApplicationIconOrNull(packageName) },
    )
}

@Composable
fun SplitTunnelingScreen(
    state: Lc<Loading, SplitTunnelingUiState>,
    onEnableSplitTunneling: (Boolean) -> Unit,
    onShowSystemAppsClick: (show: Boolean) -> Unit,
    onExcludeAppClick: (packageName: PackageName) -> Unit,
    onIncludeAppClick: (packageName: PackageName) -> Unit,
    onBackClick: () -> Unit,
    onResolveIcon: (PackageName) -> Drawable?,
    navigateToSearch: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val focusManager = LocalFocusManager.current

    ScaffoldWithSmallTopBar(
        modifier = modifier.fillMaxSize(),
        appBarTitle = stringResource(id = R.string.split_tunneling),
        navigationIcon = {
            if (state.isModal()) {
                NavigateCloseIconButton(onNavigateClose = onBackClick)
            } else {
                unlessIsDetail { NavigateBackIconButton(onNavigateBack = onBackClick) }
            }
        },
        actions = { SearchButton(onClick = navigateToSearch, enabled = state.enabled()) },
    ) { contentModifier ->
        val lazyListState = rememberLazyListState()
        LazyColumn(
            modifier =
                contentModifier
                    .drawVerticalScrollbar(
                        state = lazyListState,
                        color = MaterialTheme.colorScheme.onSurface.copy(alpha = AlphaScrollbar),
                    )
                    .background(MaterialTheme.colorScheme.surface)
                    .padding(horizontal = Dimens.sideMarginNew),
            horizontalAlignment = Alignment.CenterHorizontally,
            state = lazyListState,
        ) {
            description()
            when (state) {
                is Lc.Loading -> {
                    spacer()
                    loading()
                }
                is Lc.Content -> {
                    item(key = SplitTunnelingContentKey.SHOW_SYSTEM_APPLICATIONS) {
                        ListGroup {
                            EnabledToggle(state.value.enabled, onEnableSplitTunneling)
                            SystemAppsToggle(
                                showSystemApps = state.value.showSystemApps,
                                onShowSystemAppsClick = onShowSystemAppsClick,
                                enabled = state.value.enabled,
                            )
                        }
                    }
                    appList(
                        state = state.value,
                        focusManager = focusManager,
                        onExcludeAppClick = onExcludeAppClick,
                        onIncludeAppClick = onIncludeAppClick,
                        onResolveIcon = onResolveIcon,
                    )
                }
            }
        }
    }
}

@Composable
private fun EnabledToggle(
    enabled: Boolean,
    onEnableSplitTunneling: (Boolean) -> Unit,
) {
    SwitchListItem(
        title = stringResource(id = R.string.enable),
        isToggled = enabled,
        onCellClicked = onEnableSplitTunneling,
        position = Position.Middle,
    )
}

private fun LazyListScope.description() {
    item(key = CommonContentKey.DESCRIPTION, contentType = ContentType.DESCRIPTION) {
        ScreenDescription(
            text =
                buildString {
                    appendLine(stringResource(id = R.string.split_tunneling_description))
                    append(stringResource(id = R.string.split_tunneling_description_warning))
                },
            modifier = Modifier.padding(bottom = Dimens.mediumPadding),
        )
    }
}

private fun LazyListScope.loading() {
    item(key = CommonContentKey.PROGRESS, contentType = ContentType.PROGRESS) {
        MullvadCircularProgressIndicatorLarge()
    }
}

private fun LazyListScope.appList(
    state: SplitTunnelingUiState,
    focusManager: FocusManager,
    onExcludeAppClick: (packageName: PackageName) -> Unit,
    onIncludeAppClick: (packageName: PackageName) -> Unit,
    onResolveIcon: (PackageName) -> Drawable?,
) {
    if (state.excludedApps.isNotEmpty()) {
        excludedAppsHeaderItem(
            key = SplitTunnelingContentKey.EXCLUDED_APPLICATIONS,
            textId = R.string.exclude_applications,
            enabled = state.enabled,
            excludedAppsCount = state.excludedApps.size,
            includedAppsCount = state.includedApps.size,
        )
        appItems(
            apps = state.excludedApps,
            packageNameOf = AppItem::packageName,
            title = { AnnotatedString(it.appName) },
            focusManager = focusManager,
            onAppClick = onIncludeAppClick,
            onResolveIcon = onResolveIcon,
            enabled = state.enabled,
            excluded = true,
        )
    }
    spacer()
    if (state.includedApps.isNotEmpty()) {
        headerItem(
            key = SplitTunnelingContentKey.INCLUDED_APPLICATIONS,
            textId = R.string.all_applications,
            enabled = state.enabled,
        )
        appItems(
            apps = state.includedApps,
            packageNameOf = AppItem::packageName,
            title = { AnnotatedString(it.appName) },
            focusManager = focusManager,
            onAppClick = onExcludeAppClick,
            onResolveIcon = onResolveIcon,
            enabled = state.enabled,
            excluded = false,
        )
        spacer()
    }
}

@Suppress("LongParameterList")
internal fun <T> LazyListScope.appItems(
    apps: List<T>,
    packageNameOf: (T) -> PackageName,
    title: @Composable (T) -> AnnotatedString,
    focusManager: FocusManager,
    onAppClick: (PackageName) -> Unit,
    onResolveIcon: (PackageName) -> Drawable?,
    enabled: Boolean,
    excluded: Boolean,
) {
    listGroup(
        sectionKey =
            if (excluded) SplitTunnelingContentKey.EXCLUDED_APPLICATIONS
            else SplitTunnelingContentKey.INCLUDED_APPLICATIONS,
        rows = apps.withIndex().toList(),
        key = { packageNameOf(it.value).value },
        contentType = { ContentType.ITEM },
    ) { (index, listItem) ->
        val packageName = packageNameOf(listItem)
        var icon by retain(packageName) { mutableStateOf<IconState>(IconState.Loading) }
        LaunchedEffect(packageName) {
            @Suppress("InjectDispatcher")
            launch(Dispatchers.IO) {
                val drawable = onResolveIcon(packageName)
                icon =
                    if (
                        drawable != null && drawable.isBelowMaxByteSize() && drawable.hasValidSize()
                    ) {
                        IconState.Icon(drawable = drawable)
                    } else {
                        IconState.NoIcon
                    }
            }
        }
        SplitTunnelingListItem(
            title = title(listItem),
            iconState = icon,
            isSelected = excluded,
            isEnabled = enabled,
            position = Position.Middle,
        ) {
            // Move focus down unless the clicked item was the last in this
            // section.
            if (index < apps.size - 1) {
                focusManager.moveFocus(FocusDirection.Down)
            } else {
                focusManager.moveFocus(FocusDirection.Up)
            }

            onAppClick(packageName)
        }
    }
}

internal fun LazyListScope.headerItem(key: String, textId: Int, enabled: Boolean) {
    item(key = key, contentType = ContentType.HEADER) {
        ListHeader(
            modifier =
                Modifier.animateItem().visible(enabled).padding(bottom = Dimens.smallPadding),
            text = stringResource(id = textId),
        )
    }
}

internal fun LazyListScope.excludedAppsHeaderItem(
    key: String,
    textId: Int,
    enabled: Boolean,
    excludedAppsCount: Int,
    includedAppsCount: Int,
) {
    item(key = key, contentType = ContentType.HEADER) {
        ListHeader(
            modifier =
                Modifier.animateItem().visible(enabled).padding(bottom = Dimens.smallPadding),
            text = stringResource(id = textId),
            trailingText =
                stringResource(
                    R.string.x_out_of_y,
                    excludedAppsCount,
                    excludedAppsCount + includedAppsCount,
                ),
        )
    }
}

@Composable
private fun SystemAppsToggle(
    showSystemApps: Boolean,
    onShowSystemAppsClick: (show: Boolean) -> Unit,
    enabled: Boolean,
) {
    SwitchListItem(
        title = stringResource(id = R.string.show_system_apps),
        isToggled = showSystemApps,
        onCellClicked = onShowSystemAppsClick,
        isEnabled = enabled,
        backgroundAlpha = if (enabled) AlphaVisible else AlphaDisabled,
        position = Position.Middle,
    )
}

private fun LazyListScope.spacer() {
    item(contentType = ContentType.SPACER) {
        Spacer(modifier = Modifier.animateItem().height(Dimens.cellVerticalSpacing))
    }
}

private fun Lc<Loading, SplitTunnelingUiState>.isModal(): Boolean =
    when (this) {
        is Lc.Loading -> value.isModal
        is Lc.Content -> value.isModal
    }

private fun Lc<Loading, SplitTunnelingUiState>.enabled(): Boolean =
    when (this) {
        is Lc.Loading -> false
        is Lc.Content -> value.enabled
    }

fun PackageManager.getApplicationIconOrNull(packageName: PackageName): Drawable? =
    try {
        getApplicationIcon(packageName.value)
    } catch (e: PackageManager.NameNotFoundException) {
        // Name not found is thrown if the application is not installed
        null
    } catch (e: IllegalArgumentException) {
        // IllegalArgumentException is thrown if the application has an invalid icon
        null
    } catch (e: OutOfMemoryError) {
        // OutOfMemoryError is thrown if the icon is too large
        null
    }

object CommonContentKey {
    const val DESCRIPTION = "description"
    const val PROGRESS = "progress"
}

internal object SplitTunnelingContentKey {
    const val EXCLUDED_APPLICATIONS = "excluded"
    const val SHOW_SYSTEM_APPLICATIONS = "show_system"
    const val INCLUDED_APPLICATIONS = "included"
}
