package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import java.text.DateFormat
import java.util.Date
import net.mullvad.mullvadvpn.lib.common.compose.CollectSideEffectWithLifecycle
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateBackIconButton
import net.mullvad.mullvadvpn.lib.ui.component.dialog.TextActionDialog
import net.mullvad.mullvadvpn.lib.ui.component.listitem.NavigationListItem
import net.mullvad.mullvadvpn.lib.ui.component.text.ScreenDescription
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListItemClickArea
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadCircularProgressIndicatorMedium
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import org.koin.androidx.compose.koinViewModel

@Composable
internal fun NotesRoute(
    viewModel: NotesDecoyViewModel,
    onSettings: () -> Unit,
    export: (DecoyNote) -> Unit,
    exportFailed: Boolean,
) {
    val preferences: DecoyViewModel = koinViewModel()
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val currentPreferences by preferences.uiState.collectAsStateWithLifecycle()
    val settings = currentPreferences.settings ?: DecoySettings()
    val notes = state.notes
    val selected = state.editor
    val enabled = !state.committing
    val currentExport by rememberUpdatedState(export)
    CollectSideEffectWithLifecycle(viewModel.uiSideEffect, Lifecycle.State.RESUMED) { id ->
        viewModel.consumeEditorExport(id, currentExport)
    }
    val close = {
        selected?.let { viewModel.closeNote(it.id) }
        Unit
    }
    BackHandler(enabled = selected != null, onBack = close)
    DecoyScreen(
        title = stringResource(R.string.app_name_notes),
        onSettings = onSettings,
        navigationIcon = {
            if (selected != null) NavigateBackIconButton(enabled = enabled, onNavigateBack = close)
        },
    ) { modifier ->
        val style =
            MaterialTheme.typography.bodyLarge
                .decoyScaled(settings.notesTextSize)
                .copy(fontFamily = settings.notesFont.fontFamily())
        Column(modifier) {
            if (state.error || exportFailed) {
                ScreenDescription(stringResource(R.string.decoy_notes_error))
            }
            when {
                selected != null ->
                    NotesQuickEditor(
                        note = selected,
                        style = style,
                        enabled = enabled,
                        onClose = close,
                        onExport = { viewModel.exportNote(selected.id) },
                        onText = { viewModel.save(selected.id, it) },
                        onDelete = { viewModel.delete(selected.id) },
                    )
                notes != null ->
                    NotesList(notes, style, viewModel::create, viewModel::activate, export)
                !state.error -> MullvadCircularProgressIndicatorMedium()
            }
        }
    }
}

@Composable
private fun NotesList(
    notes: List<DecoyNote>,
    style: TextStyle,
    create: () -> Unit,
    open: (Long) -> Unit,
    export: (DecoyNote) -> Unit,
) {
    LazyColumn(
        contentPadding = PaddingValues(Dimens.mediumPadding),
        verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
    ) {
        item {
            if (notes.isEmpty()) ScreenDescription(stringResource(R.string.decoy_no_notes))
            PrimaryButton(text = stringResource(R.string.decoy_new_note), onClick = create)
        }
        items(notes, key = DecoyNote::id) { note ->
            val preview = notePreview(note.text)
            MullvadListItem(
                onClick = { open(note.id) },
                mainClickArea = ListItemClickArea.LeadingAndMain,
                trailingContent = {
                    PrimaryTextButton(
                        text = stringResource(R.string.decoy_export),
                        onClick = { export(note) },
                    )
                },
            ) {
                Column {
                    Text(
                        preview.title ?: stringResource(R.string.decoy_untitled_note),
                        style = style,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    preview.snippet?.let {
                        Text(it, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    ScreenDescription(DateFormat.getDateInstance().format(Date(note.updatedAt)))
                }
            }
        }
    }
}

@Composable
private fun NotesQuickEditor(
    note: DecoyNote,
    style: TextStyle,
    enabled: Boolean,
    onClose: () -> Unit,
    onExport: () -> Unit,
    onText: (String) -> Unit,
    onDelete: () -> Unit,
) {
    var deleting by rememberSaveable(note.id) { mutableStateOf(false) }
    Column(Modifier.padding(Dimens.mediumPadding)) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            PrimaryTextButton(
                text = stringResource(R.string.decoy_all_notes),
                onClick = onClose,
                isEnabled = enabled,
            )
            PrimaryTextButton(
                text = stringResource(R.string.decoy_export),
                onClick = onExport,
                isEnabled = enabled,
            )
            PrimaryTextButton(
                text = stringResource(R.string.delete),
                onClick = { deleting = true },
                isEnabled = enabled,
            )
        }
        DecoyTextEditor(
            text = note.text,
            onText = onText,
            label = stringResource(R.string.decoy_note_text),
            style = style,
            modifier = Modifier.weight(1f),
            enabled = enabled,
        )
    }
    if (deleting) {
        TextActionDialog(
            title = stringResource(R.string.decoy_delete_note),
            confirmLabel = stringResource(R.string.delete),
            dismissLabel = stringResource(R.string.cancel),
            onConfirm = {
                deleting = false
                onDelete()
            },
            onDismiss = { deleting = false },
        )
    }
}

@Composable
internal fun NotesSettings(font: DecoyFont, onFont: (DecoyFont) -> Unit, onExport: () -> Unit) {
    DecoyFontSettings(font, onFont)
    ListGroup {
        NavigationListItem(
            position = Position.Middle,
            title = stringResource(R.string.decoy_export_archive),
            onClick = onExport,
        )
    }
}
