package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import java.text.DateFormat
import java.util.Date
import net.mullvad.mullvadvpn.lib.common.compose.CollectSideEffectWithLifecycle
import net.mullvad.mullvadvpn.lib.ui.component.dialog.TextActionDialog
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

private val NoteTitleSize = 24.sp
private val NoteEditorSize = 18.sp
private val NoteEditorLineHeight = 28.sp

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
        title = if (selected == null) stringResource(R.string.app_name_notes) else "",
        onSettings = onSettings,
        navigationIcon = {
            if (selected != null) {
                PrimaryTextButton(
                    text = stringResource(R.string.decoy_all_notes),
                    onClick = close,
                    isEnabled = enabled,
                    leadingIcon = {
                        Icon(
                            Icons.AutoMirrored.Rounded.ArrowBack,
                            contentDescription = null,
                            modifier = Modifier.size(DecoyActionIconSize),
                        )
                    },
                )
            }
        },
        bottomBar = {
            if (selected != null) {
                NoteActions(
                    noteId = selected.id,
                    enabled = enabled,
                    onExport = { viewModel.exportNote(selected.id) },
                    onDelete = { viewModel.delete(selected.id) },
                )
            } else if (notes != null) {
                PrimaryButton(
                    text = stringResource(R.string.decoy_new_note),
                    modifier = Modifier.navigationBarsPadding().padding(Dimens.mediumPadding),
                    onClick = viewModel::create,
                )
            }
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
                        text = selected.text,
                        onText = { viewModel.save(selected.id, it) },
                        settings = settings,
                        modifier = Modifier.weight(1f),
                        enabled = enabled,
                    )
                notes != null -> NotesList(notes, style, viewModel::activate, export)
                !state.error -> MullvadCircularProgressIndicatorMedium()
            }
        }
    }
}

@Composable
private fun NotesQuickEditor(
    text: String,
    onText: (String) -> Unit,
    settings: DecoySettings,
    modifier: Modifier,
    enabled: Boolean,
) {
    val style =
        MaterialTheme.typography.bodyLarge
            .copy(
                fontSize = NoteEditorSize,
                lineHeight = NoteEditorLineHeight,
                fontFamily = settings.notesFont.fontFamily(),
            )
            .decoyScaled(settings.notesTextSize)
    val emphasis =
        style
            .copy(
                fontSize = NoteTitleSize * decoyTextScale(settings.notesTextSize),
                fontWeight = FontWeight.SemiBold,
            )
            .toSpanStyle()
    DecoyTextEditor(
        text = text,
        onText = onText,
        label = stringResource(R.string.decoy_note_text),
        style = style,
        modifier =
            modifier.padding(horizontal = Dimens.sideMargin, vertical = Dimens.mediumPadding),
        enabled = enabled,
        visualTransformation = firstLineEmphasisTransformation(emphasis),
    )
}

@Composable
private fun NotesList(
    notes: List<DecoyNote>,
    style: TextStyle,
    open: (Long) -> Unit,
    export: (DecoyNote) -> Unit,
) {
    Column(Modifier.padding(Dimens.mediumPadding)) {
        if (notes.isEmpty()) {
            ScreenDescription(stringResource(R.string.decoy_no_notes))
        } else {
            ListGroup(state = rememberLazyListState()) {
                items(notes, key = DecoyNote::id) { note ->
                    NoteListRow(note, style, { open(note.id) }, { export(note) })
                }
            }
        }
    }
}

@Composable
private fun NoteListRow(
    note: DecoyNote,
    style: TextStyle,
    onOpen: () -> Unit,
    onExport: () -> Unit,
) {
    val preview = notePreview(note.text)
    MullvadListItem(
        position = Position.Middle,
        onClick = onOpen,
        mainClickArea = ListItemClickArea.LeadingAndMain,
        trailingContent = {
            PrimaryTextButton(text = stringResource(R.string.decoy_export), onClick = onExport)
        },
    ) {
        Column(
            Modifier.padding(vertical = Dimens.mediumPadding),
            verticalArrangement = Arrangement.spacedBy(Dimens.miniPadding),
        ) {
            Text(
                preview.title ?: stringResource(R.string.decoy_untitled_note),
                style = style.copy(fontWeight = FontWeight.SemiBold),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            preview.snippet?.let {
                Text(it, style = style, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Text(
                DateFormat.getDateInstance().format(Date(note.updatedAt)),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun NoteActions(
    noteId: Long,
    enabled: Boolean,
    onExport: () -> Unit,
    onDelete: () -> Unit,
) {
    var deleting by rememberSaveable(noteId) { mutableStateOf(false) }
    Column(Modifier.navigationBarsPadding()) {
        HorizontalDivider(
            thickness = Dimens.listItemDivider,
            color = MaterialTheme.colorScheme.outlineVariant,
        )
        Row(
            Modifier.fillMaxWidth().padding(horizontal = Dimens.smallPadding),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            PrimaryTextButton(
                text = stringResource(R.string.decoy_export),
                onClick = onExport,
                isEnabled = enabled,
            )
            PrimaryTextButton(
                text = stringResource(R.string.delete),
                onClick = { deleting = true },
                isEnabled = enabled,
                colors =
                    ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
            )
        }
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
        MullvadListItem(
            position = Position.Middle,
            onClick = onExport,
        ) {
            Text(stringResource(R.string.decoy_export_archive))
        }
    }
}
