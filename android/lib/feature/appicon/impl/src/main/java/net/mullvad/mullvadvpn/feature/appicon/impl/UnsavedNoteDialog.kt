package net.mullvad.mullvadvpn.feature.appicon.impl

import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.tooling.preview.Preview
import net.mullvad.mullvadvpn.lib.ui.component.dialog.TextActionDialog
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme

@Preview
@Composable
private fun PreviewUnsavedNoteDialog() {
    AppTheme { UnsavedNoteDialog(onRetry = {}, onDiscard = {}, onCancel = {}) }
}

/** Tells that the icon did not change because a note could not be saved. Leaving it keeps both. */
@Composable
internal fun UnsavedNoteDialog(
    onRetry: () -> Unit,
    onDiscard: () -> Unit,
    onCancel: () -> Unit,
) {
    var confirmDiscard by rememberSaveable { mutableStateOf(false) }
    if (confirmDiscard) {
        TextActionDialog(
            title = stringResource(R.string.discard_changes),
            confirmLabel = stringResource(R.string.discard),
            dismissLabel = stringResource(R.string.cancel),
            onConfirm = onDiscard,
            onDismiss = { confirmDiscard = false },
            destructive = true,
        )
    } else {
        TextActionDialog(
            title = stringResource(R.string.app_icon_unsaved_note_title),
            confirmLabel = stringResource(R.string.try_again),
            dismissLabel = stringResource(R.string.discard),
            onConfirm = onRetry,
            onDismiss = { confirmDiscard = true },
            onDismissRequest = onCancel,
        ) {
            Text(stringResource(R.string.app_icon_unsaved_note_description))
        }
    }
}
