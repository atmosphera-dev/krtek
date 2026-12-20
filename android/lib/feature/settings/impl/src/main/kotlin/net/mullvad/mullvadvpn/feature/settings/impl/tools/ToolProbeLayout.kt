package net.mullvad.mullvadvpn.feature.settings.impl.tools

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateBackIconButton
import net.mullvad.mullvadvpn.lib.ui.component.textfield.CustomTextField
import net.mullvad.mullvadvpn.lib.ui.component.textfield.ErrorSupportingText
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.VariantButton
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens

@Composable
internal fun ToolProbeLayout(title: Int, onBack: () -> Unit, content: @Composable () -> Unit) {
    ScaffoldWithSmallTopBar(
        appBarTitle = stringResource(title),
        navigationIcon = { NavigateBackIconButton(onNavigateBack = onBack) },
    ) { modifier ->
        Column(
            modifier =
                modifier
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = Dimens.sideMarginNew, vertical = Dimens.groupSpacing),
            verticalArrangement = Arrangement.spacedBy(Dimens.sectionSpacing),
        ) {
            content()
        }
    }
}

internal data class ProbeField(val label: Int, val example: Int, val invalid: Int, val action: Int)

@Composable
internal fun ToolProbeInput(
    field: ProbeField,
    text: String,
    running: Boolean,
    invalid: Boolean,
    onEdit: (String) -> Unit,
    onStart: () -> Unit,
    onStop: (() -> Unit)? = null,
) {
    val focus = LocalFocusManager.current
    val submit = {
        focus.clearFocus()
        onStart()
    }
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        CustomTextField(
            value = text,
            keyboardType = KeyboardType.Uri,
            onValueChanged = onEdit,
            onSubmit = { if (!running) submit() },
            isEnabled = !running,
            labelText = stringResource(field.label),
            placeholder = { Text(stringResource(field.example)) },
            isValidValue = !invalid,
            isDigitsOnlyAllowed = false,
            modifier = Modifier.testTag("tools_probe_target"),
            supportingText =
                if (invalid) {
                    { ErrorSupportingText(stringResource(field.invalid)) }
                } else null,
        )
        if (running && onStop != null) {
            PrimaryButton(
                onClick = onStop,
                text = stringResource(R.string.tools_stop),
                modifier = Modifier.fillMaxWidth().testTag("tools_probe_action"),
            )
        } else {
            VariantButton(
                onClick = submit,
                text = stringResource(field.action),
                modifier = Modifier.fillMaxWidth().testTag("tools_probe_action"),
                isEnabled = !running,
                isLoading = running,
            )
        }
    }
}
