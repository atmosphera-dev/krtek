package net.mullvad.mullvadvpn.feature.managedevices.impl.confirmation

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.tooling.preview.PreviewParameter
import net.mullvad.mullvadvpn.core.EmptyNavigator
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.feature.managedevices.api.ManageDevicesRemoveConfirmationNavResult
import net.mullvad.mullvadvpn.feature.managedevices.impl.R
import net.mullvad.mullvadvpn.lib.model.Device
import net.mullvad.mullvadvpn.lib.ui.component.dialog.NegativeConfirmationDialog
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme

@Preview
@Composable
private fun PreviewManageDevicesRemoveConfirmationDialog(
    @PreviewParameter(ManageDeviceRemoveConfirmationPreviewParameterProvider::class) device: Device
) {
    AppTheme { ManageDevicesRemoveConfirmation(EmptyNavigator, device = device) }
}

@Composable
fun ManageDevicesRemoveConfirmation(navigator: Navigator, device: Device) {
    val description = stringResource(R.string.manage_devices_confirm_removal_description_line2)
    val title = device.titleText()
    NegativeConfirmationDialog(
        message =
            buildAnnotatedString {
                appendLine(title)
                appendLine()
                append(description)
            },
        messageStyle = MaterialTheme.typography.bodyMedium,
        messageColor = MaterialTheme.colorScheme.onSurfaceVariant,
        confirmationText = stringResource(R.string.remove_button),
        onConfirm = {
            navigator.goBack(result = ManageDevicesRemoveConfirmationNavResult(device.id))
        },
        onBack = { navigator.goBack() },
    )
}

@Composable
private fun Device.titleText(): String =
    stringResource(id = R.string.manage_devices_confirm_removal_description_line1, displayName())
