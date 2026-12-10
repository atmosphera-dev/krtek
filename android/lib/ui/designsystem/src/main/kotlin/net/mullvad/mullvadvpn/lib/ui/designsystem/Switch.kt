package net.mullvad.mullvadvpn.lib.ui.designsystem

import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchColors
import androidx.compose.material3.SwitchDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.tooling.preview.Preview
import net.mullvad.mullvadvpn.lib.ui.designsystem.preview.PreviewColumn
import net.mullvad.mullvadvpn.lib.ui.tag.SWITCH_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaDisabled
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive

@Preview(backgroundColor = 0xFF000000, showBackground = true)
@Composable
private fun PreviewMullvadSwitch() {
    PreviewColumn() {
        MullvadSwitch(checked = true, onCheckedChange = null)
        MullvadSwitch(checked = false, onCheckedChange = null)
        MullvadSwitch(checked = true, onCheckedChange = null, enabled = false)
        MullvadSwitch(checked = false, onCheckedChange = null, enabled = false)
    }
}

@Composable
fun MullvadSwitch(
    checked: Boolean,
    onCheckedChange: ((Boolean) -> Unit)?,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    colors: SwitchColors = mullvadSwitchColors(),
    interactionSource: MutableInteractionSource = remember { MutableInteractionSource() },
    content: @Composable (() -> Unit)? = null,
) {
    Switch(
        checked = checked,
        onCheckedChange = onCheckedChange,
        modifier = modifier.testTag(SWITCH_TEST_TAG),
        thumbContent = content,
        enabled = enabled,
        colors = colors,
        interactionSource = interactionSource,
    )
}

@Composable
fun mullvadSwitchColors(): SwitchColors =
    SwitchDefaults.colors(
        checkedThumbColor = MaterialTheme.colorScheme.background,
        checkedTrackColor = MaterialTheme.colorScheme.positive,
        checkedBorderColor = MaterialTheme.colorScheme.positive,
        uncheckedThumbColor = MaterialTheme.colorScheme.onSurfaceVariant,
        uncheckedTrackColor = MaterialTheme.colorScheme.background,
        uncheckedBorderColor = MaterialTheme.colorScheme.outline,
        disabledCheckedThumbColor = MaterialTheme.colorScheme.onSurface.copy(alpha = AlphaDisabled),
        disabledCheckedTrackColor = MaterialTheme.colorScheme.surfaceContainerHigh,
        disabledCheckedBorderColor = MaterialTheme.colorScheme.outlineVariant,
        disabledUncheckedThumbColor =
            MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = AlphaDisabled),
        disabledUncheckedTrackColor = MaterialTheme.colorScheme.background,
        disabledUncheckedBorderColor = MaterialTheme.colorScheme.outlineVariant,
    )
