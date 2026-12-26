package net.mullvad.mullvadvpn.lib.ui.component.text

import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle

/** Text that is used at the top of the screen, it gives information about the screen. */
@Composable
fun ScreenDescription(
    text: AnnotatedString,
    modifier: Modifier = Modifier,
    inlineContent: Map<String, InlineTextContent> = mapOf(),
    style: TextStyle = MaterialTheme.typography.labelLarge,
    minLines: Int = 1,
) {
    Text(
        text = text,
        style = style,
        minLines = minLines,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        inlineContent = inlineContent,
        modifier = modifier,
    )
}

@Composable
fun ScreenDescription(
    text: String,
    modifier: Modifier = Modifier,
    inlineContent: Map<String, InlineTextContent> = mapOf(),
    style: TextStyle = MaterialTheme.typography.labelLarge,
    minLines: Int = 1,
) {
    ScreenDescription(
        text = AnnotatedString(text),
        modifier = modifier,
        inlineContent = inlineContent,
        style = style,
        minLines = minLines,
    )
}
