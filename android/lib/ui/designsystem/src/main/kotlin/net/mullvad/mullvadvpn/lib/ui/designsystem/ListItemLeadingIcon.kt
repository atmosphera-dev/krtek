package net.mullvad.mullvadvpn.lib.ui.designsystem

import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import net.mullvad.mullvadvpn.lib.ui.tag.LIST_ITEM_LEADING_ICON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive

@Composable
fun ListItemLeadingIcon(
    imageVector: ImageVector,
    modifier: Modifier = Modifier,
    contentDescription: String? = null,
    tint: Color = MaterialTheme.colorScheme.positive,
) {
    Icon(
        imageVector = imageVector,
        contentDescription = contentDescription,
        tint = tint,
        modifier =
            modifier
                .padding(end = Dimens.smallPadding)
                .size(Dimens.listIconSize)
                .testTag(LIST_ITEM_LEADING_ICON_TEST_TAG),
    )
}
