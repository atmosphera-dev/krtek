package net.mullvad.mullvadvpn.feature.home.impl

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import net.mullvad.mullvadvpn.lib.payment.model.PaymentStatus
import net.mullvad.mullvadvpn.lib.ui.component.TopBarIconAction
import net.mullvad.mullvadvpn.lib.ui.designsystem.OutlinedPanel
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.tag.PLAY_PAYMENT_INFO_ICON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens

@Composable
internal fun PaymentStatusRow(
    status: PaymentStatus,
    onInfoClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    OutlinedPanel(modifier = modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier.padding(start = Dimens.sideMarginNew),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                modifier = Modifier.weight(1f),
                text =
                    stringResource(
                        when (status) {
                            PaymentStatus.PENDING -> R.string.payment_status_pending_short
                            PaymentStatus.PURCHASED_UNVERIFIED ->
                                R.string.payment_status_verification_failed
                        }
                    ),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurface,
            )
            TopBarIconAction(
                icon = Icons.Rounded.Info,
                contentDescription = stringResource(R.string.more_information),
                onClick = onInfoClick,
                modifier = Modifier.testTag(PLAY_PAYMENT_INFO_ICON_TEST_TAG),
            )
        }
    }
}
