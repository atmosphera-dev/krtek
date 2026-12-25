package net.mullvad.mullvadvpn.feature.appicon.impl

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Warning
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.dropUnlessResumed
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.initialAdvancedExpanded
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.obfuscationSections
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.requiresFirstScreenWarning
import net.mullvad.mullvadvpn.lib.common.Lc
import net.mullvad.mullvadvpn.lib.common.compose.isTv
import net.mullvad.mullvadvpn.lib.common.compose.showSnackbarImmediately
import net.mullvad.mullvadvpn.lib.common.compose.unlessIsDetail
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.annotatedStringResource
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateBackIconButton
import net.mullvad.mullvadvpn.lib.ui.component.dialog.TextActionDialog
import net.mullvad.mullvadvpn.lib.ui.component.griditem.AppIconAndTitleGridItem
import net.mullvad.mullvadvpn.lib.ui.component.griditem.AppIconArtwork
import net.mullvad.mullvadvpn.lib.ui.component.listitem.ExpandableListItem
import net.mullvad.mullvadvpn.lib.ui.component.text.ScreenDescription
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadCircularProgressIndicatorMedium
import net.mullvad.mullvadvpn.lib.ui.designsystem.OutlinedPanel
import net.mullvad.mullvadvpn.lib.ui.designsystem.SectionHeading
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive
import org.koin.androidx.compose.koinViewModel

@Preview
@Composable
private fun PreviewAppIconScreen() {
    AppTheme {
        AppIconScreen(
            state =
                Lc.Content(
                    AppIconUiState(
                        availableObfuscations = AppObfuscation.entries,
                        currentAppObfuscation = AppObfuscation.DEFAULT,
                    )
                ),
            snackbarHostState = SnackbarHostState(),
            onObfuscationSelected = {},
            onBackClick = {},
        )
    }
}

@Composable
fun AppIcon(navigator: Navigator) {
    val viewModel = koinViewModel<AppIconViewModel>()
    val uiState = viewModel.uiState.collectAsStateWithLifecycle().value

    val snackbarHostState = remember { SnackbarHostState() }
    val resources = LocalResources.current
    LaunchedEffect(uiState.contentOrNull()?.applyingChange) {
        if (uiState.contentOrNull()?.applyingChange == true) {
            launch {
                snackbarHostState.showSnackbarImmediately(
                    message = resources.getString(R.string.applying_changes),
                    duration = SnackbarDuration.Indefinite,
                )
            }
        }
    }

    AppIconScreen(
        state = uiState,
        snackbarHostState = snackbarHostState,
        onObfuscationSelected = askForWeatherLocation(viewModel::setAppObfuscation),
        onBackClick = dropUnlessResumed { navigator.goBack() },
    )
    if (uiState.contentOrNull()?.blockedByUnsavedNote != null) {
        UnsavedNoteDialog(
            onRetry = viewModel::retryBlockedSwitch,
            onDiscard = viewModel::discardNoteAndSwitch,
            onCancel = viewModel::cancelBlockedSwitch,
        )
    }
}

@Composable
fun AppIconScreen(
    state: Lc<Unit, AppIconUiState>,
    snackbarHostState: SnackbarHostState,
    onObfuscationSelected: (AppObfuscation) -> Unit,
    onBackClick: () -> Unit,
) {
    ScaffoldWithSmallTopBar(
        snackbarHostState = snackbarHostState,
        appBarTitle = stringResource(id = R.string.app_icon),
        navigationIcon = {
            unlessIsDetail { NavigateBackIconButton(onNavigateBack = onBackClick) }
        },
    ) { modifier ->
        when (state) {
            is Lc.Content -> AppIconGallery(state.value, onObfuscationSelected, modifier)
            is Lc.Loading ->
                Box(modifier, contentAlignment = Alignment.Center) {
                    MullvadCircularProgressIndicatorMedium()
                }
        }
    }
}

@Composable
private fun AppIconGallery(
    state: AppIconUiState,
    onObfuscationSelected: (AppObfuscation) -> Unit,
    modifier: Modifier,
) {
    var pendingTarget by rememberSaveable { mutableStateOf<AppObfuscation?>(null) }
    val eligibleTarget = pendingTarget?.takeIf(state::canSelectObfuscation)
    LaunchedEffect(state, pendingTarget) {
        val target = pendingTarget
        if (target != null && !state.canSelectObfuscation(target)) {
            pendingTarget = null
        }
    }

    fun select(target: AppObfuscation) {
        if (pendingTarget != null || !state.canSelectObfuscation(target)) return
        if (requiresFirstScreenWarning(target)) {
            pendingTarget = target
        } else {
            onObfuscationSelected(target)
        }
    }

    fun confirmSelection() {
        val target = pendingTarget ?: return
        pendingTarget = null
        if (state.canSelectObfuscation(target)) onObfuscationSelected(target)
    }

    AppIconChoices(state, ::select, modifier)
    eligibleTarget?.let { target ->
        FirstScreenWarningDialog(
            target = target,
            onConfirm = ::confirmSelection,
            onDismiss = { pendingTarget = null },
        )
    }
}

internal fun AppIconUiState.canSelectObfuscation(target: AppObfuscation): Boolean =
    !applyingChange && target != currentAppObfuscation && target in availableObfuscations

@Composable
private fun AppIconChoices(
    state: AppIconUiState,
    onSelect: (AppObfuscation) -> Unit,
    modifier: Modifier,
) {
    val sections =
        remember(state.availableObfuscations) {
            obfuscationSections(state.availableObfuscations)
        }
    val selected = state.currentAppObfuscation
    var advancedExpanded by
        rememberSaveable(selected) { mutableStateOf(initialAdvancedExpanded(selected)) }
    val enabled = !state.applyingChange
    Column(
        modifier =
            modifier
                .verticalScroll(rememberScrollState())
                .padding(horizontal = Dimens.groupSpacing)
                .padding(bottom = Dimens.groupSpacing)
                .selectableGroup(),
        verticalArrangement = Arrangement.spacedBy(Dimens.sectionSpacing),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(Dimens.groupTextSpacing)) {
            ChangeWarning()
            DefaultIconCard(
                item = sections.default,
                selected = selected == sections.default,
                enabled = enabled,
                onClick = { onSelect(sections.default) },
            )
        }
        GallerySection(R.string.theme_colors, R.string.theme_colors_description) {
            HelmetGrid(sections.helmetColors, selected, enabled, onSelect)
        }
        ExpandableListItem(
            modifier = Modifier.fillMaxWidth(),
            title = stringResource(R.string.app_icon_advanced),
            isExpanded = advancedExpanded,
            onCellClicked = { advancedExpanded = it },
            wholeRowOnly = true,
        )
        if (advancedExpanded) {
            GallerySection(R.string.light_disguise, R.string.light_disguise_description) {
                DisguiseTiles(sections.lightDisguises, selected, enabled, onSelect)
            }
            GallerySection(R.string.strongest_disguise, R.string.strongest_disguise_description) {
                OutlinedPanel(Modifier.fillMaxWidth()) {
                    Text(
                        text = stringResource(R.string.app_icon_return_path),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurface,
                        modifier =
                            Modifier.padding(
                                horizontal = Dimens.groupSpacing,
                                vertical = Dimens.groupTextSpacing,
                            ),
                    )
                }
                DisguiseTiles(sections.strongestDisguises, selected, enabled, onSelect)
            }
        }
        ScreenDescription(
            text = stringResource(R.string.appearance_description_warning_restart),
            style = MaterialTheme.typography.bodyMedium,
        )
    }
}

@Composable
private fun FirstScreenWarningDialog(
    target: AppObfuscation,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
) {
    val label = stringResource(target.labelId)
    TextActionDialog(
        title = stringResource(R.string.app_icon_switch_title, label),
        confirmLabel = stringResource(R.string.app_icon_switch_confirm, label),
        dismissLabel = stringResource(R.string.cancel),
        onConfirm = onConfirm,
        onDismiss = onDismiss,
        body = {
            Column(
                modifier = Modifier.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(Dimens.groupSpacing),
            ) {
                ScreenDescription(
                    text = stringResource(R.string.app_icon_first_screen, label),
                    style = MaterialTheme.typography.bodyMedium,
                )
                Text(
                    text = stringResource(R.string.app_icon_return_path),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurface,
                )
                ScreenDescription(
                    text = stringResource(R.string.app_icon_switch_close),
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
        },
    )
}

@Composable
private fun ChangeWarning() {
    Row(horizontalArrangement = Arrangement.spacedBy(Dimens.groupTextSpacing)) {
        Icon(
            imageVector = Icons.Outlined.Warning,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.error,
            modifier = Modifier.size(20.dp),
        )
        Text(
            text = annotatedStringResource(R.string.appearance_description_warning),
            style = MaterialTheme.typography.bodyMedium,
        )
    }
}

@Composable
private fun DefaultIconCard(
    item: AppObfuscation,
    selected: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    GalleryCard(selected, enabled, onClick, Modifier.fillMaxWidth()) {
        Row(
            modifier =
                Modifier.padding(
                    horizontal = Dimens.groupSpacing,
                    vertical = Dimens.groupTextSpacing,
                ),
            horizontalArrangement = Arrangement.spacedBy(Dimens.groupSpacing),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            AppIconArtwork(
                appIcon = item.previewIcon(),
                modifier = Modifier.size(80.dp).previewShape(),
            )
            Column(Modifier.weight(1f)) {
                Text(
                    text = stringResource(item.labelId),
                    style = MaterialTheme.typography.titleMedium.copy(fontSize = 21.sp),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = stringResource(R.string.hint_default),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    style = MaterialTheme.typography.bodyMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (selected) {
                Icon(imageVector = Icons.Rounded.Check, contentDescription = null)
            }
        }
    }
}

@Composable
private fun GallerySection(title: Int, description: Int, content: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.groupTextSpacing)) {
        Column(verticalArrangement = Arrangement.spacedBy(Dimens.tinyPadding)) {
            SectionHeading(
                text = stringResource(title),
                style = MaterialTheme.typography.titleSmall.copy(fontSize = 19.sp),
                color = LocalContentColor.current,
                inset = 0.dp,
            )
            ScreenDescription(
                text = stringResource(description),
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        content()
    }
}

@Composable
private fun HelmetGrid(
    entries: List<AppObfuscation>,
    current: AppObfuscation?,
    enabled: Boolean,
    onSelect: (AppObfuscation) -> Unit,
) {
    OutlinedPanel {
        Column(
            modifier = Modifier.padding(Dimens.groupTextSpacing),
            verticalArrangement = Arrangement.spacedBy(Dimens.groupTextSpacing),
        ) {
            entries.chunked(HELMET_COLUMNS).forEach { items ->
                Row(horizontalArrangement = Arrangement.spacedBy(Dimens.groupTextSpacing)) {
                    items.forEach { item ->
                        HelmetTile(
                            item,
                            selected = item == current,
                            enabled = enabled,
                            onClick = { onSelect(item) },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun HelmetTile(
    item: AppObfuscation,
    selected: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
    modifier: Modifier,
) {
    val shape = if (isTv()) MaterialTheme.shapes.small else CircleShape
    val ring =
        if (selected) Modifier.border(2.dp, MaterialTheme.colorScheme.positive, shape) else Modifier
    Box(
        modifier = modifier.iconChoice(shape, selected, enabled, onClick).sizeIn(minHeight = 60.dp),
        contentAlignment = Alignment.Center,
    ) {
        Box {
            AppIconArtwork(
                appIcon = item.previewIcon(),
                contentDescription = stringResource(item.accessibilityLabelId),
                modifier = Modifier.size(48.dp).then(ring).clip(shape),
            )
            if (selected) {
                SelectionBadge(Modifier.align(Alignment.BottomEnd))
            }
        }
    }
}

@Composable
private fun DisguiseTiles(
    entries: List<AppObfuscation>,
    current: AppObfuscation?,
    enabled: Boolean,
    onSelect: (AppObfuscation) -> Unit,
) {
    Row(horizontalArrangement = Arrangement.spacedBy(Dimens.groupTextSpacing)) {
        entries.forEach { item ->
            val selected = item == current
            GalleryCard(selected, enabled, { onSelect(item) }, Modifier.weight(1f)) {
                AppIconAndTitleGridItem(
                    appTitle = stringResource(item.labelId),
                    appIcon = item.previewIcon(),
                    modifier =
                        Modifier.padding(horizontal = Dimens.groupTextSpacing, vertical = 12.dp),
                    iconModifier = Modifier.size(64.dp).previewShape(),
                    titleStyle =
                        MaterialTheme.typography.titleMedium.copy(
                            fontSize = if (entries.size >= 3) 13.sp else 15.sp
                        ),
                    badge = { if (selected) SelectionBadge() },
                )
            }
        }
    }
}

@Composable
private fun GalleryCard(
    selected: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
    modifier: Modifier,
    content: @Composable () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val shape = MaterialTheme.shapes.large
    OutlinedPanel(
        modifier = modifier.iconChoice(shape, selected, enabled, onClick),
        contentColor = if (selected) colors.positive else colors.onSurface,
        border =
            if (selected) BorderStroke(2.dp, colors.positive)
            else BorderStroke(1.dp, colors.outlineVariant),
        content = content,
    )
}

@Composable
private fun SelectionBadge(modifier: Modifier = Modifier) {
    Surface(
        modifier = modifier.size(20.dp),
        shape = CircleShape,
        color = MaterialTheme.colorScheme.positive,
        contentColor = MaterialTheme.colorScheme.background,
    ) {
        Box(contentAlignment = Alignment.Center) {
            Icon(
                imageVector = Icons.Rounded.Check,
                contentDescription = null,
                modifier = Modifier.size(14.dp),
            )
        }
    }
}

private fun Modifier.iconChoice(
    shape: Shape,
    selected: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
): Modifier =
    clip(shape).selectable(selected, enabled = enabled, role = Role.RadioButton, onClick = onClick)

@Composable private fun AppObfuscation.previewIcon(): Int = if (isTv()) bannerId else iconId

@Composable private fun Modifier.previewShape(): Modifier = if (isTv()) this else clip(CircleShape)

private const val HELMET_COLUMNS = 5
