package net.mullvad.mullvadvpn.lib.ui.component.listitem

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AccountBalance
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.takeOrElse
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import net.mullvad.mullvadvpn.lib.ui.component.preview.PreviewColumn
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListItemColors
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListItemDefaults
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListItemLeadingIcon
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position

@Preview
@Composable
private fun PreviewExternalLinkListItem() {
    PreviewColumn(Modifier.background(MaterialTheme.colorScheme.surface)) {
        IconListItem(
            title = "Navigation sample",
            leadingIcon = Icons.Rounded.Settings,
            onClick = {},
        )
        IconListItem(
            title = "Navigation sample",
            leadingIcon = Icons.Rounded.AccountBalance,
            onClick = {},
        )
    }
}

@Composable
fun IconListItem(
    modifier: Modifier = Modifier,
    title: String,
    singeLine: Boolean = true,
    leadingIcon: ImageVector,
    colors: ListItemColors = ListItemDefaults.colors(),
    contentDescription: String? = null,
    position: Position = Position.Single,
    isEnabled: Boolean = true,
    leadingIconTint: Color = Color.Unspecified,
    testTag: String? = null,
    titleEndPadding: Dp = 0.dp,
    onClick: (() -> Unit)?,
) {
    MullvadListItem(
        modifier = modifier,
        content = {
            Text(
                text = title,
                modifier = Modifier.padding(end = titleEndPadding),
                maxLines = if (singeLine) 1 else Int.MAX_VALUE,
                overflow = TextOverflow.Ellipsis,
            )
        },
        leadingContent = {
            ListItemLeadingIcon(
                imageVector = leadingIcon,
                contentDescription = contentDescription,
                tint = leadingIconTint.takeOrElse { LocalContentColor.current },
            )
        },
        position = position,
        colors = colors,
        onClick = onClick,
        testTag = testTag,
        isEnabled = isEnabled,
    )
}
