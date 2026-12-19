package net.mullvad.mullvadvpn.feature.customlist.impl.screen.discard

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.tooling.preview.Preview
import net.mullvad.mullvadvpn.core.EmptyNavigator
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.feature.customlist.api.DiscardCustomListChangesConfirmedNavResult
import net.mullvad.mullvadvpn.lib.ui.component.dialog.TextActionDialog
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme

@Preview
@Composable
private fun PreviewDiscardChangesDialog() {
    AppTheme { DiscardChanges(EmptyNavigator) }
}

@Composable
fun DiscardChanges(navigator: Navigator) {
    TextActionDialog(
        title = stringResource(R.string.discard_changes),
        confirmLabel = stringResource(R.string.discard),
        dismissLabel = stringResource(R.string.keep_editing),
        onConfirm = { navigator.goBack(result = DiscardCustomListChangesConfirmedNavResult) },
        onDismiss = { navigator.goBack() },
        destructive = true,
    )
}
