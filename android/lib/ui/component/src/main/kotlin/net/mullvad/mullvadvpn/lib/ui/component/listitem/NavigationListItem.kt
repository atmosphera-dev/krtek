package net.mullvad.mullvadvpn.lib.ui.component.listitem

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Error
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import net.mullvad.mullvadvpn.lib.ui.component.R
import net.mullvad.mullvadvpn.lib.ui.component.preview.PreviewColumn
import net.mullvad.mullvadvpn.lib.ui.designsystem.Hierarchy
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.PaletteTokens
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive
import net.mullvad.mullvadvpn.lib.ui.theme.color.warning
import net.mullvad.mullvadvpn.lib.ui.util.applyIf

private val TrailingValueMaxWidth = 128.dp

@Preview
@Composable
private fun PreviewNavigationListItem() {
    PreviewColumn(Modifier.background(MaterialTheme.colorScheme.surface)) {
        NavigationListItem(title = "Navigation sample", showWarning = false, onClick = {})
        NavigationListItem(
            hierarchy = Hierarchy.Child1,
            title = "Navigation sample",
            showWarning = true,
            onClick = {},
        )
        NavigationListItem(
            hierarchy = Hierarchy.Child1,
            title = "Navigation sample",
            subtitle = "Navigation sample",
            showWarning = false,
            onClick = {},
        )
        NavigationListItem(
            hierarchy = Hierarchy.Child1,
            title = "Navigation sample",
            subtitle = "Navigation sample",
            showNotificationDot = true,
            onClick = {},
        )
    }
}

@Suppress("ComposableLambdaParameterNaming")
@Composable
fun NavigationListItem(
    modifier: Modifier = Modifier,
    hierarchy: Hierarchy = Hierarchy.Parent,
    position: Position = Position.Single,
    title: String,
    subtitle: String? = null,
    singeLine: Boolean = true,
    subTitleTextDirection: TextDirection = TextDirection.Unspecified,
    showWarning: Boolean = false,
    showNotificationDot: Boolean = false,
    isRowEnabled: Boolean = true,
    onClick: (() -> Unit)?,
    testTag: String? = null,
    trailingValue: String? = null,
    leadingIcon: ImageVector? = null,
) {
    MullvadListItem(
        modifier = modifier,
        hierarchy = hierarchy,
        position = position,
        onClick = onClick,
        isEnabled = isRowEnabled,
        testTag = testTag,
        leadingContent = {
            if (showWarning) {
                Icon(
                    imageVector = Icons.Rounded.Error,
                    modifier = Modifier.padding(end = Dimens.smallPadding),
                    contentDescription = stringResource(R.string.warning),
                    tint = MaterialTheme.colorScheme.error,
                )
            } else if (leadingIcon != null) {
                Icon(
                    imageVector = leadingIcon,
                    modifier = Modifier.padding(end = Dimens.smallPadding),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.positive,
                )
            }
        },
        content = {
            val inset = if (onClick == null) Dimens.mediumPadding else 0.dp
            Box(Modifier.padding(end = inset)) {
                NavigationRowContent(
                    title,
                    subtitle,
                    trailingValue,
                    singeLine,
                    subTitleTextDirection,
                )
            }
        },
        trailingContentMinWidth = 0.dp,
        trailingContent =
            if (onClick == null) null
            else {
                {
                    Row(
                        modifier =
                            Modifier.padding(horizontal = Dimens.smallPadding).applyIf(
                                showNotificationDot
                            ) {
                                padding(end = Dimens.notificationDotSize)
                            }
                    ) {
                        if (showNotificationDot) {
                            Box(
                                modifier =
                                    Modifier.align(Alignment.CenterVertically)
                                        .size(Dimens.notificationDotSize)
                                        .background(MaterialTheme.colorScheme.warning, CircleShape)
                            )
                        }
                        Icon(
                            modifier = Modifier,
                            imageVector = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                            contentDescription = stringResource(R.string.navigate),
                            tint = PaletteTokens.Chevron,
                        )
                    }
                }
            },
    )
}

@Composable
private fun NavigationRowContent(
    title: String,
    subtitle: String?,
    trailingValue: String?,
    singleLine: Boolean,
    subtitleDirection: TextDirection,
) {
    if (trailingValue == null && subtitle == null && singleLine) {
        FittingListItemTitle(title)
    } else if (trailingValue == null) {
        TitleAndSubtitle(title, subtitle, singleLine, subTitleTextDirection = subtitleDirection)
    } else {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.padding(end = Dimens.smallPadding)) {
                TitleAndSubtitle(
                    title,
                    subtitle,
                    singleLine,
                    subTitleTextDirection = subtitleDirection,
                )
            }
            Text(
                text = trailingValue,
                modifier = Modifier.widthIn(max = TrailingValueMaxWidth),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
internal fun FittingListItemTitle(title: String) {
    val style = LocalTextStyle.current
    BasicText(
        text = title,
        style = style.copy(color = LocalContentColor.current),
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        autoSize =
            TextAutoSize.StepBased(
                minFontSize = MaterialTheme.typography.bodyMedium.fontSize,
                maxFontSize = style.fontSize,
            ),
    )
}
