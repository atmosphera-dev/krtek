package net.mullvad.mullvadvpn.lib.ui.component.griditem

import android.graphics.drawable.AdaptiveIconDrawable
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.core.content.res.ResourcesCompat
import androidx.core.graphics.drawable.toBitmap
import net.mullvad.mullvadvpn.lib.ui.component.R
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.util.applyIfNotNull

private val APP_ICON_SIZE = 60.dp

@Preview
@Composable
private fun PreviewAppIconAndTitleGridItem() {
    AppTheme {
        FlowRow(Modifier.background(MaterialTheme.colorScheme.surfaceDim)) {
            AppIconAndTitleGridItem(
                appTitle = "Obfuscation",
                appIcon = R.mipmap.ic_launcher_notes,
                onClick = {},
            )
            AppIconAndTitleGridItem(
                appTitle = "Obfuscation",
                appIcon = R.mipmap.ic_banner,
                onClick = {},
            )
        }
    }
}

@Composable
fun AppIconAndTitleGridItem(
    modifier: Modifier = Modifier,
    appTitle: String,
    appIcon: Int,
    appIconContentDescription: String? = null,
    onClick: (() -> Unit)? = null,
    testTag: String? = null,
    iconModifier: Modifier = Modifier.size(APP_ICON_SIZE),
    titleStyle: TextStyle = MaterialTheme.typography.bodyMedium,
    badge: @Composable () -> Unit = {},
) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
        modifier =
            modifier
                .applyIfNotNull(testTag) { testTag(it) }
                .applyIfNotNull(onClick) { clickable(onClick = it) },
    ) {
        Box(contentAlignment = Alignment.BottomEnd) {
            AppIconArtwork(
                appIcon = appIcon,
                contentDescription = appIconContentDescription,
                modifier = iconModifier,
            )
            badge()
        }
        Spacer(modifier = Modifier.height(Dimens.tinyPadding))
        Text(
            text = appTitle,
            style = titleStyle,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
fun AppIconArtwork(
    appIcon: Int,
    modifier: Modifier = Modifier,
    contentDescription: String? = null,
) {
    val resources = LocalResources.current
    val bitmap =
        remember(resources, appIcon) {
            (ResourcesCompat.getDrawable(resources, appIcon, null) as? AdaptiveIconDrawable)
                ?.toBitmap()
                ?.asImageBitmap()
        }
    if (bitmap != null) {
        Icon(
            bitmap = bitmap,
            contentDescription = contentDescription,
            modifier = modifier,
            tint = Color.Unspecified,
        )
    } else {
        Icon(
            painter = painterResource(appIcon),
            contentDescription = contentDescription,
            modifier = modifier,
            tint = Color.Unspecified,
        )
    }
}
