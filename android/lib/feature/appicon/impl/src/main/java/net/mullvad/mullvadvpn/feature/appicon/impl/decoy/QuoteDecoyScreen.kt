package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateBackIconButton
import net.mullvad.mullvadvpn.lib.ui.component.dialog.TextActionDialog
import net.mullvad.mullvadvpn.lib.ui.component.listitem.NavigationListItem
import net.mullvad.mullvadvpn.lib.ui.component.text.ScreenDescription
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadCircularProgressIndicatorMedium
import net.mullvad.mullvadvpn.lib.ui.designsystem.OutlinedPanel
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import org.koin.androidx.compose.koinViewModel

@Composable
internal fun QuoteRoute(onSettings: () -> Unit, transferFailed: Boolean) {
    val viewModel: QuoteDecoyViewModel = koinViewModel()
    val preferences: DecoyViewModel = koinViewModel()
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val currentPreferences by preferences.uiState.collectAsStateWithLifecycle()
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle, viewModel) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) { viewModel.loadToday() }
    }
    DecoyScreen(
        title = stringResource(R.string.app_name_quote_of_the_day),
        onSettings = onSettings,
    ) { modifier ->
        DecoyScrollColumn(modifier) {
            if (transferFailed) {
                ScreenDescription(stringResource(R.string.decoy_quote_transfer_error))
            }
            when {
                state.loading -> MullvadCircularProgressIndicatorMedium()
                state.error -> ScreenDescription(stringResource(R.string.decoy_quote_read_error))
                else -> {
                    val entry = state.selected
                    if (entry == null) ScreenDescription(stringResource(R.string.decoy_no_quotes))
                    else DailyQuotePanel(entry, currentPreferences.settings ?: DecoySettings())
                }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                PrimaryTextButton(
                    text = stringResource(R.string.decoy_previous),
                    isEnabled = state.hasPrevious,
                    onClick = { viewModel.browse(-1) },
                )
                PrimaryTextButton(
                    text = stringResource(R.string.next),
                    isEnabled = state.hasNext,
                    onClick = { viewModel.browse(1) },
                )
            }
        }
    }
}

@Composable
private fun DailyQuotePanel(entry: DailyQuote, settings: DecoySettings) {
    val size = settings.quoteTextSize
    val family = settings.quoteFont.fontFamily()
    OutlinedPanel(Modifier.fillMaxWidth()) {
        Column(
            Modifier.padding(Dimens.mediumPadding),
            verticalArrangement = Arrangement.spacedBy(Dimens.mediumPadding),
        ) {
            ScreenDescription(
                entry.date.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.LONG))
            )
            Text(
                entry.quote.text,
                style =
                    MaterialTheme.typography.headlineSmall
                        .decoyScaled(size)
                        .copy(fontFamily = family),
            )
            entry.quote.author?.let { author ->
                Text(
                    author,
                    style =
                        MaterialTheme.typography.bodyLarge
                            .decoyScaled(size)
                            .copy(fontFamily = family),
                )
            }
        }
    }
}

@Composable
internal fun QuoteSettings(
    font: DecoyFont,
    onFont: (DecoyFont) -> Unit,
    onImport: () -> Unit,
    onExport: () -> Unit,
    onEdit: () -> Unit,
) {
    DecoyFontSettings(font, onFont)
    ListGroup {
        NavigationListItem(
            position = Position.Middle,
            title = stringResource(R.string.decoy_edit_quotes),
            onClick = onEdit,
        )
        NavigationListItem(
            position = Position.Middle,
            title = stringResource(R.string.import_overrides_import),
            onClick = onImport,
        )
        NavigationListItem(
            position = Position.Middle,
            title = stringResource(R.string.decoy_export),
            onClick = onExport,
        )
    }
}

@Composable
internal fun QuoteEditor(onBack: () -> Unit) {
    val viewModel: QuoteEditorViewModel = koinViewModel()
    val preferences: DecoyViewModel = koinViewModel()
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val currentPreferences by preferences.uiState.collectAsStateWithLifecycle()
    val settings = currentPreferences.settings ?: DecoySettings()
    var confirmDiscard by rememberSaveable { mutableStateOf(false) }
    val back = { if (state.dirty) confirmDiscard = true else onBack() }
    BackHandler { if (!state.saving) back() }
    ScaffoldWithSmallTopBar(
        appBarTitle = stringResource(R.string.decoy_edit_quotes),
        navigationIcon = { NavigateBackIconButton(onNavigateBack = back, enabled = !state.saving) },
        actions = {
            PrimaryTextButton(
                text = stringResource(R.string.save),
                onClick = { viewModel.save(onBack) },
                isEnabled = state.dirty && !state.saving,
            )
        },
    ) { modifier ->
        Column(modifier.padding(Dimens.mediumPadding)) {
            if (state.error) ScreenDescription(stringResource(R.string.decoy_quote_read_error))
            state.text?.let { text ->
                val count = parseQuotes(text).size
                ScreenDescription(pluralStringResource(R.plurals.decoy_quote_count, count, count))
                DecoyTextEditor(
                    text = text,
                    onText = viewModel::edit,
                    label = stringResource(R.string.decoy_quotes_text),
                    style =
                        MaterialTheme.typography.bodyLarge
                            .decoyScaled(settings.quoteTextSize)
                            .copy(fontFamily = settings.quoteFont.fontFamily()),
                    modifier = Modifier.weight(1f),
                    enabled = !state.saving,
                )
            }
        }
    }
    if (confirmDiscard) {
        TextActionDialog(
            title = stringResource(R.string.discard_changes),
            confirmLabel = stringResource(R.string.discard),
            dismissLabel = stringResource(R.string.cancel),
            onConfirm = {
                confirmDiscard = false
                viewModel.discard()
                onBack()
            },
            onDismiss = { confirmDiscard = false },
        )
    }
}
