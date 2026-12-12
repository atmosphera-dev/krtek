package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AccountCircle
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.tag.TOP_BAR_ACCOUNT_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.TOP_BAR_SETTINGS_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive

@Composable
internal fun MainConnectionTopBar(
    state: ConnectUiState,
    onAccount: () -> Unit,
    onSettings: () -> Unit,
) {
    Row(
        Modifier.fillMaxWidth()
            .background(MaterialTheme.colorScheme.background)
            .windowInsetsPadding(
                WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal)
            )
            .heightIn(min = 64.dp)
            .padding(start = Dimens.mediumPadding, end = Dimens.tinyPadding),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            stringResource(R.string.main_wordmark),
            color = MaterialTheme.colorScheme.positive,
            style = MaterialTheme.typography.headlineSmall.copy(fontSize = 26.sp),
            maxLines = 1,
        )
        Box(
            Modifier.weight(1f).padding(start = Dimens.tinyPadding),
            contentAlignment = Alignment.CenterEnd,
        ) {
            MainAccountPill(
                deviceName = state.deviceName?.takeIf(String::isNotBlank),
                days = state.daysLeftUntilExpiry,
                onClick = onAccount,
            )
        }
        MainSettingsButton(state.showMigrationGuideNotificationDot, onSettings)
    }
}

@Composable
private fun MainAccountPill(deviceName: String?, days: Long?, onClick: () -> Unit) {
    val label = stringResource(R.string.settings_account)
    val text =
        when {
            days == null -> null
            days < 0 -> stringResource(R.string.out_of_time)
            else ->
                stringResource(
                    R.string.main_days_left,
                    pluralStringResource(R.plurals.days, days.toInt(), days.toInt()),
                )
        }
    Surface(
        onClick = onClick,
        modifier =
            Modifier.testTag(TOP_BAR_ACCOUNT_BUTTON_TEST_TAG).semantics {
                contentDescription = label
            },
        shape = CircleShape,
        color = MaterialTheme.colorScheme.surfaceContainer,
        border = BorderStroke(Dimens.thinBorderWidth, MaterialTheme.colorScheme.outlineVariant),
    ) {
        Row(
            Modifier.heightIn(min = 36.dp).padding(horizontal = Dimens.smallPadding),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Dimens.tinyPadding),
        ) {
            Icon(Icons.Rounded.AccountCircle, null, Modifier.size(16.dp))
            if (deviceName != null) {
                Text(
                    deviceName,
                    modifier = Modifier.weight(1f, fill = false),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (text != null) {
                if (deviceName != null) {
                    VerticalDivider(
                        modifier = Modifier.height(Dimens.smallIconSize),
                        thickness = Dimens.thinBorderWidth,
                        color = MaterialTheme.colorScheme.outlineVariant,
                    )
                }
                Text(
                    text,
                    style = MaterialTheme.typography.labelMedium,
                    maxLines = 1,
                )
            }
        }
    }
}

@Composable
private fun MainSettingsButton(showDot: Boolean, onClick: () -> Unit) {
    IconButton(onClick = onClick, modifier = Modifier.testTag(TOP_BAR_SETTINGS_BUTTON_TEST_TAG)) {
        Box {
            Icon(Icons.Rounded.Settings, stringResource(R.string.settings))
            if (showDot) {
                Box(
                    Modifier.align(Alignment.TopEnd)
                        .size(Dimens.notificationDotSize)
                        .background(MaterialTheme.colorScheme.background, CircleShape)
                        .padding(Dimens.notificationDotInset)
                        .background(MaterialTheme.colorScheme.error, CircleShape)
                )
            }
        }
    }
}
