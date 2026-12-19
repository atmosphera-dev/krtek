package net.mullvad.mullvadvpn.lib.ui.component

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateBackIconButton
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive
import net.mullvad.mullvadvpn.lib.ui.theme.shape.GroupShape

@Composable
fun SearchField(
    query: String,
    placeholder: String,
    onChange: (String) -> Unit,
    onSearch: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    onBack: (() -> Unit)? = null,
) {
    val colors = MaterialTheme.colorScheme
    val accent = colors.positive
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    BasicTextField(
        modifier = modifier.fillMaxWidth(),
        value = query,
        onValueChange = onChange,
        enabled = enabled,
        singleLine = true,
        textStyle =
            MaterialTheme.typography.bodyLarge.copy(
                color = if (enabled) colors.onSurface else colors.onSurfaceVariant
            ),
        interactionSource = interactionSource,
        cursorBrush = SolidColor(accent),
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = { onSearch() }),
        decorationBox = { field ->
            Row(
                Modifier.heightIn(min = 48.dp)
                    .clip(GroupShape)
                    .background(colors.surfaceContainer)
                    .border(
                        width = if (focused) 2.dp else 1.dp,
                        color = if (focused) accent else colors.outlineVariant,
                        shape = GroupShape,
                    ),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (onBack != null) {
                    NavigateBackIconButton(modifier = Modifier.size(48.dp), onNavigateBack = onBack)
                } else {
                    Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
                        Icon(
                            Icons.Rounded.Search,
                            contentDescription = null,
                            tint = colors.onSurfaceVariant,
                        )
                    }
                }
                Box(Modifier.weight(1f).padding(end = 8.dp)) {
                    if (query.isEmpty()) {
                        Text(
                            text = placeholder,
                            color = colors.onSurfaceVariant,
                            style = MaterialTheme.typography.bodyLarge,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    field()
                }
                if (shouldShowSearchClear(query, enabled)) {
                    IconButton(modifier = Modifier.size(48.dp), onClick = { onChange("") }) {
                        Icon(
                            imageVector = Icons.Rounded.Close,
                            contentDescription = stringResource(R.string.clear_input),
                            tint = colors.onSurface,
                        )
                    }
                }
            }
        },
    )
}

internal fun shouldShowSearchClear(query: String, enabled: Boolean): Boolean =
    enabled && query.isNotBlank()
