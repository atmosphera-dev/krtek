package net.mullvad.mullvadvpn.feature.serveripoverride.impl.reset

import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.tooling.preview.Preview
import androidx.lifecycle.compose.dropUnlessResumed
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.feature.serveripoverride.api.ResetServerIpOverrideConfirmationNavResult
import net.mullvad.mullvadvpn.lib.common.compose.CollectSideEffectWithLifecycle
import net.mullvad.mullvadvpn.lib.ui.designsystem.ActionButtonPair
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.tag.RESET_SERVER_IP_OVERRIDE_CANCEL_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.RESET_SERVER_IP_OVERRIDE_RESET_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import org.koin.androidx.compose.koinViewModel

@Preview
@Composable
private fun PreviewResetServerIpOverridesConfirmationDialog() {
    AppTheme {
        ResetServerIpOverridesConfirmationDialog(onClearAllOverrides = {}, onNavigateBack = {})
    }
}

@Composable
fun ResetServerIpOverridesConfirmation(navigator: Navigator) {
    val vm: ResetServerIpOverridesConfirmationViewModel = koinViewModel()

    CollectSideEffectWithLifecycle(vm.uiSideEffect) {
        val clearSuccessful =
            when (it) {
                ResetServerIpOverridesConfirmationUiSideEffect.OverridesCleared -> true
                is ResetServerIpOverridesConfirmationUiSideEffect.OverridesError -> false
            }
        navigator.goBack(result = ResetServerIpOverrideConfirmationNavResult(clearSuccessful))
    }
    ResetServerIpOverridesConfirmationDialog(
        onClearAllOverrides = vm::clearAllOverrides,
        onNavigateBack = dropUnlessResumed { navigator.goBack() },
    )
}

@Composable
fun ResetServerIpOverridesConfirmationDialog(
    onClearAllOverrides: () -> Unit,
    onNavigateBack: () -> Unit,
) {
    AlertDialog(
        containerColor = MaterialTheme.colorScheme.surface,
        confirmButton = {
            ActionButtonPair(
                confirmModifier = Modifier.testTag(RESET_SERVER_IP_OVERRIDE_RESET_TEST_TAG),
                cancelModifier = Modifier.testTag(RESET_SERVER_IP_OVERRIDE_CANCEL_TEST_TAG),
                confirmText = stringResource(R.string.server_ip_overrides_reset_reset_button),
                cancelText = stringResource(R.string.cancel),
                onConfirm = onClearAllOverrides,
                onCancel = onNavigateBack,
                destructive = true,
            )
        },
        title = {
            Text(
                text = stringResource(id = R.string.server_ip_overrides_reset_title),
                color = MaterialTheme.colorScheme.onSurface,
            )
        },
        text = {
            Text(
                text = stringResource(id = R.string.server_ip_overrides_reset_body),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.labelLarge,
            )
        },
        onDismissRequest = onNavigateBack,
    )
}
