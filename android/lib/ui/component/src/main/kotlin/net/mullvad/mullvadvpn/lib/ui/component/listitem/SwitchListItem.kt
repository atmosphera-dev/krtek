package net.mullvad.mullvadvpn.lib.ui.component.listitem

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.takeOrElse
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.tooling.preview.Preview
import net.mullvad.mullvadvpn.lib.ui.component.R
import net.mullvad.mullvadvpn.lib.ui.designsystem.Hierarchy
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListItemLeadingIcon
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadSwitch
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.resource.R as CommonR
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.util.applyIfNotNull

@Preview
@Composable
private fun PreviewSwitchListItem() {
    AppTheme {
        SwitchListItem(
            title = "Checkbox Title",
            isEnabled = true,
            isToggled = true,
            onCellClicked = {},
            onInfoClicked = {},
        )
    }
}

@Composable
fun SwitchListItem(
    modifier: Modifier = Modifier,
    hierarchy: Hierarchy = Hierarchy.Parent,
    position: Position = Position.Single,
    title: String,
    isToggled: Boolean,
    isEnabled: Boolean = true,
    singeLine: Boolean = true,
    testTag: String? = null,
    backgroundAlpha: Float = 1f,
    onCellClicked: (Boolean) -> Unit,
    onInfoClicked: (() -> Unit)? = null,
    leadingIcon: ImageVector? = null,
    subtitleColor: Color = Color.Unspecified,
    wholeRowToggle: Boolean = false,
    actionLabel: String? = null,
    subtitle: (@Composable () -> Unit)? = null,
) {
    val rowModifier =
        if (wholeRowToggle) {
            modifier.switchRow(isToggled, isEnabled, actionLabel, testTag, onCellClicked)
        } else {
            modifier
        }
    MullvadListItem(
        modifier =
            rowModifier.applyIfNotNull(onInfoClicked) { focusProperties { canFocus = false } },
        hierarchy = hierarchy,
        position = position,
        isEnabled = isEnabled,
        testTag = testTag.takeUnless { wholeRowToggle },
        backgroundAlpha = backgroundAlpha,
        onClick = if (wholeRowToggle) null else ({ onCellClicked(!isToggled) }),
        leadingContent = leadingIcon?.let { { ListItemLeadingIcon(it) } },
        content = {
            SwitchRowContent(title, singeLine, wholeRowToggle, subtitleColor, subtitle)
        },
        trailingContent = {
            Row(
                modifier = Modifier.fillMaxHeight(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (onInfoClicked != null) {
                    Box(
                        modifier =
                            Modifier.width(ListItemComponentTokens.infoIconContainerWidth)
                                .fillMaxHeight(),
                        contentAlignment = Alignment.Center,
                    ) {
                        IconButton(onClick = onInfoClicked) {
                            Icon(
                                imageVector = Icons.Rounded.Info,
                                contentDescription = stringResource(id = R.string.more_information),
                            )
                        }
                    }
                }

                Box(modifier = Modifier.fillMaxHeight().padding(end = Dimens.smallPadding)) {
                    MullvadSwitch(
                        modifier = Modifier.align(Alignment.Center),
                        checked = isToggled,
                        onCheckedChange = onCellClicked.takeUnless { wholeRowToggle },
                        enabled = isEnabled,
                    )
                }
            }
        },
    )
}

@Composable
private fun Modifier.switchRow(
    checked: Boolean,
    enabled: Boolean,
    actionLabel: String?,
    testTag: String?,
    onCheckedChange: (Boolean) -> Unit,
): Modifier {
    val switchLabel = stringResource(if (checked) CommonR.string.on else CommonR.string.off)
    return applyIfNotNull(testTag) { testTag(it) }
        .toggleable(
            value = checked,
            enabled = enabled,
            role = Role.Switch,
            onValueChange = onCheckedChange,
        )
        .semantics {
            stateDescription = switchLabel
            actionLabel?.let { contentDescription = it }
        }
}

@Composable
private fun SwitchRowContent(
    title: String,
    singleLine: Boolean,
    wholeRowToggle: Boolean,
    subtitleColor: Color,
    subtitle: (@Composable () -> Unit)?,
) {
    Column(
        if (wholeRowToggle) Modifier.padding(vertical = Dimens.smallPadding)
        else Modifier.padding(end = Dimens.smallPadding)
    ) {
        when {
            !singleLine -> Text(title)
            wholeRowToggle -> Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis)
            else -> FittingListItemTitle(title)
        }
        if (subtitle != null) {
            val color = subtitleColor.takeOrElse { LocalContentColor.current }
            CompositionLocalProvider(LocalContentColor provides color, content = subtitle)
        }
    }
}
