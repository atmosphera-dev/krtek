package net.mullvad.mullvadvpn.lib.ui.component.dialog

import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import net.mullvad.mullvadvpn.lib.ui.designsystem.ActionButtonPair
import net.mullvad.mullvadvpn.lib.ui.util.applyIfNotNull

@Composable
fun TextActionDialog(
    title: String,
    confirmLabel: String,
    dismissLabel: String,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
    onDismissRequest: () -> Unit = onDismiss,
    confirmTestTag: String? = null,
    dismissTestTag: String? = null,
    destructive: Boolean = false,
    body: (@Composable () -> Unit)? = null,
) {
    AlertDialog(
        onDismissRequest = onDismissRequest,
        title = { Text(title) },
        text = body,
        confirmButton = {
            ActionButtonPair(
                confirmText = confirmLabel,
                cancelText = dismissLabel,
                onConfirm = onConfirm,
                onCancel = onDismiss,
                confirmModifier = Modifier.applyIfNotNull(confirmTestTag) { testTag(it) },
                cancelModifier = Modifier.applyIfNotNull(dismissTestTag) { testTag(it) },
                destructive = destructive,
            )
        },
    )
}
