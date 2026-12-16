package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import net.mullvad.mullvadvpn.lib.ui.component.textfield.mullvadDarkTextFieldColors

internal fun DecoyFont.fontFamily(): FontFamily =
    when (this) {
        DecoyFont.Sans -> FontFamily.SansSerif
        DecoyFont.Serif -> FontFamily.Serif
        DecoyFont.Monospace -> FontFamily.Monospace
        DecoyFont.Cursive -> FontFamily.Cursive
    }

@Composable
internal fun DecoyTextEditor(
    text: String,
    onText: (String) -> Unit,
    label: String,
    style: TextStyle,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    TextField(
        value = text,
        onValueChange = onText,
        modifier = modifier.fillMaxWidth(),
        label = { Text(label) },
        textStyle = style,
        colors = mullvadDarkTextFieldColors(),
        enabled = enabled,
    )
}
