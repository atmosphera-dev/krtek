package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Block
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import net.mullvad.mullvadvpn.lib.model.InAppNotification
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.TunnelState
import net.mullvad.mullvadvpn.lib.ui.component.tunnelErrorReason
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.tag.CIRCULAR_PROGRESS_INDICATOR_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.MAIN_CONNECTION_HERO_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.MAIN_STATUS_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.paused
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive
import net.mullvad.mullvadvpn.lib.ui.theme.shape.GroupShape

@Composable
internal fun MainConnectionContent(
    state: ConnectUiState,
    insets: PaddingValues,
    actions: MainMullvadActions,
    onWireGuardChanged: (LocalNetworkAccess, Boolean) -> Unit,
    onWireGuardSettings: () -> Unit,
    notification: @Composable (InAppNotification) -> Unit,
) {
    val mullvad = mullvadStatus(state.tunnelState)
    val wireGuard =
        wireGuardStatus(
            state.wireGuard.policy?.homeTunnels?.singleOrNull()?.enabled == true,
            state.wireGuard.carrier,
            state.wireGuard.unprotected,
        )
    val banner = state.inAppNotification
    var detailsExpanded by
        rememberSaveable(state.tunnelState.isConnectingOrConnected()) { mutableStateOf(false) }

    Box(Modifier.padding(insets).fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        Column(
            modifier =
                Modifier.widthIn(max = Dimens.connectionCardMaxWidth)
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState())
                    .padding(
                        start = Dimens.mediumPadding,
                        end = Dimens.mediumPadding,
                        bottom = Dimens.mediumPadding,
                    ),
            verticalArrangement = Arrangement.spacedBy(Dimens.mediumPadding),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            if (banner != null && banner !is InAppNotification.TunnelStateBlocked) {
                notification(banner)
            }
            MainConnectionHero(
                state,
                mullvad,
                wireGuard,
                detailsExpanded || banner is InAppNotification.NewDevice,
                onOpenWireGuardPortSettings = actions.wireGuardPortSettings,
            )
            if (mullvad == MainConnectionStatus.Connecting) {
                MainBlockedWhileConnecting()
            } else if (banner is InAppNotification.TunnelStateBlocked) {
                notification(banner)
            }
            MainMullvadGroup(
                state,
                mullvad,
                detailsExpanded,
                { detailsExpanded = !detailsExpanded },
                actions,
            )
            MainWireGuardGroup(state.wireGuard, wireGuard, onWireGuardChanged, onWireGuardSettings)
        }
    }
}

@Composable
internal fun MainConnectionHero(
    state: ConnectUiState,
    mullvad: MainConnectionStatus,
    wireGuard: MainConnectionStatus,
    compact: Boolean,
    onOpenWireGuardPortSettings: () -> Unit = {},
) {
    val status = statusText(mullvad, wireGuard, state.wireGuard.unprotected)
    val names = connectionNames(mullvad, wireGuard)
    val subtitle = names?.let { stringResource(it) } ?: state.internetLocation.asString()
    Column(
        modifier = Modifier.testTag(MAIN_CONNECTION_HERO_TEST_TAG),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            Modifier.fillMaxWidth().height(if (compact) 148.dp else 206.dp),
            contentAlignment = Alignment.Center,
        ) {
            MainMascot(mascotFor(mullvad, wireGuard))
        }
        Text(
            stringResource(status),
            modifier = Modifier.padding(top = Dimens.smallPadding).testTag(MAIN_STATUS_TEST_TAG),
            style = MaterialTheme.typography.displaySmall,
            color =
                when (status) {
                    R.string.connected -> MaterialTheme.colorScheme.positive
                    R.string.disconnected,
                    R.string.disconnecting,
                    R.string.main_connection_blocked,
                    R.string.ranges_unprotected_status,
                    R.string.error_state -> MaterialTheme.colorScheme.error
                    R.string.home_tunnel_paused -> MaterialTheme.colorScheme.paused
                    R.string.home_tunnel_waiting_for_network ->
                        MaterialTheme.colorScheme.onSurfaceVariant
                    else -> MaterialTheme.colorScheme.onSurface
                },
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        if (subtitle.isNotBlank()) {
            Text(
                subtitle,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (status == R.string.main_connection_blocked && state.tunnelState is TunnelState.Error) {
            Text(
                state.tunnelState.errorState.tunnelErrorReason(onOpenWireGuardPortSettings),
                modifier = Modifier.widthIn(max = 300.dp).padding(top = Dimens.tinyPadding),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodyMedium,
                textAlign = TextAlign.Center,
            )
        }
        val note = wireGuardTrafficNote(mullvad, wireGuard, state.wireGuard.lockdown)
        if (note != null) {
            Text(
                stringResource(note),
                modifier = Modifier.widthIn(max = 300.dp).padding(top = Dimens.tinyPadding),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodyMedium,
                textAlign = TextAlign.Center,
            )
        }
    }
}

@Composable
internal fun MainBlockedWhileConnecting() {
    val pink = MaterialTheme.colorScheme.error
    Surface(
        modifier = Modifier.fillMaxWidth(),
        shape = GroupShape,
        color = MaterialTheme.colorScheme.surfaceContainer,
        border = BorderStroke(Dimens.thinBorderWidth, pink.copy(alpha = 0.3f)),
    ) {
        Column {
            Row(
                modifier = Modifier.padding(Dimens.mediumPadding),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Dimens.mediumPadding),
            ) {
                Icon(Icons.Rounded.Block, contentDescription = null, tint = pink)
                Column {
                    Text(
                        stringResource(R.string.main_blocked_while_connecting),
                        style = MaterialTheme.typography.titleMedium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        stringResource(R.string.main_blocked_while_connecting_detail),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            LinearProgressIndicator(
                Modifier.fillMaxWidth().testTag(CIRCULAR_PROGRESS_INDICATOR_TEST_TAG),
                color = pink,
                trackColor = pink.copy(alpha = 0.12f),
            )
        }
    }
}
