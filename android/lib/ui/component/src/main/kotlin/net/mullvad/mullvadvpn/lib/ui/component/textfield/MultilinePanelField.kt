package net.mullvad.mullvadvpn.lib.ui.component.textfield

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import net.mullvad.mullvadvpn.lib.ui.designsystem.OutlinedPanel
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive

@Composable
fun MultilinePanelField(
    text: String,
    placeholder: String,
    onChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    errorMessage: String? = null,
    textStyle: TextStyle = MaterialTheme.typography.bodyLarge,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
) {
    val colors = MaterialTheme.colorScheme
    val accent = colors.positive
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val edge =
        when {
            errorMessage != null -> colors.error
            focused -> accent
            else -> colors.outlineVariant
        }
    BasicTextField(
        value = text,
        onValueChange = onChange,
        modifier =
            modifier.fillMaxWidth().semantics {
                if (errorMessage != null) error(errorMessage)
            },
        enabled = enabled,
        textStyle =
            textStyle.copy(color = if (enabled) colors.onSurface else colors.onSurfaceVariant),
        cursorBrush = SolidColor(accent),
        keyboardOptions = keyboardOptions,
        interactionSource = interactionSource,
        decorationBox = { inner ->
            OutlinedPanel(
                color = colors.surfaceContainer,
                border = BorderStroke(if (focused || errorMessage != null) 2.dp else 1.dp, edge),
            ) {
                Box(Modifier.padding(Dimens.sideMarginNew)) {
                    if (text.isEmpty()) {
                        Text(placeholder, color = colors.onSurfaceVariant, style = textStyle)
                    }
                    inner()
                }
            }
        },
    )
}
