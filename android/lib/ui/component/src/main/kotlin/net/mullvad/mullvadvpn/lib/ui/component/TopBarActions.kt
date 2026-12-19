package net.mullvad.mullvadvpn.lib.ui.component

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.PaletteTokens
import net.mullvad.mullvadvpn.lib.ui.theme.shape.GroupShape

@Composable
fun TopBarIconAction(
    icon: ImageVector,
    contentDescription: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    val colors = MaterialTheme.colorScheme
    IconButton(onClick = onClick, enabled = enabled, modifier = modifier.size(48.dp)) {
        Icon(
            imageVector = icon,
            contentDescription = contentDescription,
            tint = if (enabled) colors.onSurface else colors.onSurfaceVariant,
        )
    }
}

@Composable
fun TopBarOverflowMenu(
    contentDescription: String,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    content: @Composable ColumnScope.(close: () -> Unit) -> Unit,
) {
    var expanded by remember(enabled) { mutableStateOf(false) }
    Box {
        TopBarIconAction(
            icon = Icons.Rounded.MoreVert,
            contentDescription = contentDescription,
            onClick = { expanded = true },
            modifier = modifier,
            enabled = enabled,
        )
        DropdownMenu(
            expanded = expanded && enabled,
            onDismissRequest = { expanded = false },
            shape = GroupShape,
            containerColor = PaletteTokens.MenuPanel,
            tonalElevation = 0.dp,
            shadowElevation = 8.dp,
            border = BorderStroke(Dimens.thinBorderWidth, PaletteTokens.MenuEdge),
        ) {
            content { expanded = false }
        }
    }
}
