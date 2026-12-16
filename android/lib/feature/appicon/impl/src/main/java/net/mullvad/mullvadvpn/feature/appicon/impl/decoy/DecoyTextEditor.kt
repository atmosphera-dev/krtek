package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.VisualTransformation
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive

@Composable
internal fun DecoyFont.fontFamily(): FontFamily =
    when (this) {
        DecoyFont.Sans -> MaterialTheme.typography.bodyLarge.fontFamily ?: FontFamily.SansSerif
        DecoyFont.Serif -> MaterialTheme.typography.headlineMedium.fontFamily ?: FontFamily.Serif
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
    visualTransformation: VisualTransformation = VisualTransformation.None,
) {
    // Name the pane without replacing the text Android accessibility traverses.
    Box(modifier.fillMaxSize().semantics { paneTitle = label }) {
        BasicTextField(
            value = text,
            onValueChange = onText,
            modifier = Modifier.fillMaxSize(),
            textStyle = style.copy(color = MaterialTheme.colorScheme.onSurface),
            cursorBrush = SolidColor(MaterialTheme.colorScheme.positive),
            enabled = enabled,
            visualTransformation = visualTransformation,
        )
    }
}
