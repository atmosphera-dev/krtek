package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.AltRoute
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Place
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Security
import androidx.compose.material.icons.rounded.VpnKey
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import net.mullvad.mullvadvpn.feature.home.impl.connect.connectioninfo.FeatureIndicatorsPanel
import net.mullvad.mullvadvpn.feature.home.impl.connect.connectioninfo.text
import net.mullvad.mullvadvpn.lib.model.FeatureIndicator
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.canBeSwitched
import net.mullvad.mullvadvpn.lib.ui.component.homePauseStatus
import net.mullvad.mullvadvpn.lib.ui.component.listitem.ExpandableListItem
import net.mullvad.mullvadvpn.lib.ui.component.listitem.IconListItem
import net.mullvad.mullvadvpn.lib.ui.component.listitem.NavigationListItem
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SwitchListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListItemLeadingIcon
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.tag.CONNECT_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.CONNECT_CARD_HEADER_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.LOCATION_INFO_CONNECTION_IN_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.LOCATION_INFO_CONNECTION_OUT_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.RECONNECT_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.SELECT_LOCATION_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.paused
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive

@Composable
internal fun MainMullvadGroup(
    state: ConnectUiState,
    status: MainConnectionStatus,
    expanded: Boolean,
    onExpand: () -> Unit,
    actions: MainMullvadActions,
) {
    ListGroup {
        val toggle = mullvadToggle(status)
        SwitchListItem(
            position = Position.Middle,
            title = stringResource(R.string.settings_mullvad_section),
            leadingIcon = Icons.Rounded.Security,
            isToggled = toggle.checked,
            isEnabled = toggle.action != null,
            testTag = CONNECT_BUTTON_TEST_TAG,
            onCellClicked = { actions.toggle() },
            wholeRowToggle = true,
            actionLabel = toggle.action?.let { stringResource(it.label) },
            subtitleColor = status.color(),
            subtitle = { MainConnectionStatusText(status) },
        )
        MainMullvadLocation(state, actions.location)
        if (state.tunnelState.isConnectingOrConnected()) {
            IconListItem(
                position = Position.Middle,
                title = stringResource(R.string.reconnect),
                leadingIcon = Icons.Rounded.Refresh,
                leadingIconTint = MaterialTheme.colorScheme.positive,
                onClick = actions.reconnect,
                testTag = RECONNECT_BUTTON_TEST_TAG,
                titleEndPadding = Dimens.smallPadding,
            )
            MainActiveFeatures(state.tunnelState.featureIndicators().orEmpty(), actions.feature)
            val details = state.tunnelState.toConnectionsDetails()
            if (details != null) {
                MainDetails(details, expanded, onExpand)
            }
        }
    }
}

@Composable
private fun MainMullvadLocation(state: ConnectUiState, onClick: (() -> Unit)?) {
    val tunnelLocation =
        state.internetLocation.takeIf { state.tunnelState.isConnectingOrConnected() }
    val name = tunnelLocation.asString().ifEmpty { stringResource(R.string.main_location) }
    NavigationListItem(
        position = Position.Middle,
        title = name,
        subtitle = tunnelLocation.hostnameText(),
        trailingValue = state.selectedRelayItemTitle.takeIf { tunnelLocation == null },
        leadingIcon = Icons.Rounded.Place,
        testTag = SELECT_LOCATION_BUTTON_TEST_TAG,
        onClick = onClick,
    )
}

@Composable
private fun MainActiveFeatures(
    features: List<FeatureIndicator>,
    onNavigate: (FeatureIndicator) -> Unit,
) {
    var expanded by rememberSaveable { mutableStateOf(false) }
    val value = features.map { it.text() }.joinToString()
    MainInfoRow(
        title = stringResource(R.string.connect_panel_active_features),
        icon = Icons.Rounded.AutoAwesome,
        onClick = if (features.isEmpty()) null else ({ expanded = !expanded }),
        value = { MainRowValue(value.ifEmpty { stringResource(R.string.none) }) },
    )
    if (expanded && features.isNotEmpty()) {
        FeatureIndicatorsPanel(features, true, { expanded = false }, onNavigate)
    }
}

@Composable
private fun MainDetails(details: ConnectionDetails, expanded: Boolean, onExpand: () -> Unit) {
    ExpandableListItem(
        position = Position.Middle,
        title = stringResource(R.string.connect_panel_connection_details),
        leadingIcon = Icons.Rounded.Info,
        isExpanded = expanded,
        onCellClicked = { onExpand() },
        wholeRowOnly = true,
        chevronEndPadding = Dimens.mediumPadding,
        testTag = CONNECT_CARD_HEADER_TEST_TAG,
    )
    if (expanded) {
        MainDetailRow(
            stringResource(R.string.connection_details_in),
            details.inAddress,
            LOCATION_INFO_CONNECTION_IN_TEST_TAG,
        )
        MainDetailRow(
            stringResource(R.string.main_out_address, stringResource(R.string.ipv4)),
            details.outIpv4Address,
            LOCATION_INFO_CONNECTION_OUT_TEST_TAG,
        )
        MainDetailRow(
            stringResource(R.string.main_out_address, stringResource(R.string.ipv6)),
            details.outIpv6Address,
            LOCATION_INFO_CONNECTION_OUT_TEST_TAG,
        )
    }
}

@Composable
private fun MainDetailRow(title: String, value: String?, tag: String) {
    if (value != null) {
        MainInfoRow(
            title = title,
            value = {
                SelectionContainer { MainRowValue(value, Modifier.testTag(tag)) }
            },
        )
    }
}

@Composable
internal fun MainWireGuardGroup(
    state: MainWireGuardState,
    status: MainConnectionStatus,
    onSettingChanged: (LocalNetworkAccess, Boolean) -> Unit,
    onSettings: (() -> Unit)?,
) {
    val policy = state.policy
    val tunnel = policy?.homeTunnels?.singleOrNull()
    val title = stringResource(R.string.settings_wireguard_section)
    ListGroup {
        SwitchListItem(
            position = Position.Middle,
            title = title,
            leadingIcon = Icons.Rounded.VpnKey,
            isToggled = tunnel?.enabled == true,
            isEnabled =
                tunnel != null &&
                    tunnel.canBeSwitched(state.carrier) &&
                    policy.validationError() == null &&
                    !state.saving,
            testTag = "home_tunnel_enabled",
            onCellClicked = { enabled ->
                if (policy != null && tunnel != null) onSettingChanged(policy, enabled)
            },
            wholeRowToggle = true,
            subtitleColor = status.color(),
            subtitle = {
                val paused = state.carrier as? HomeTunnelState.PausedByCondition
                MainConnectionStatusText(
                    status,
                    paused
                        ?.takeIf { status == MainConnectionStatus.Paused }
                        ?.let { homePauseStatus(it.reason, state.network) },
                )
            },
        )
        if (state.locationMissing) {
            NavigationListItem(
                position = Position.Middle,
                title = stringResource(R.string.home_tunnel_location_missing),
                showWarning = true,
                testTag = "home_tunnel_location_missing",
                onClick = onSettings,
            )
        }
        when {
            policy == null -> Unit
            tunnel == null ->
                NavigationListItem(
                    position = Position.Middle,
                    title = stringResource(R.string.home_tunnel_add),
                    leadingIcon = Icons.Rounded.Add,
                    onClick = onSettings,
                )
            else ->
                NavigationListItem(
                    position = Position.Middle,
                    title = stringResource(R.string.home_tunnel_routed_ranges),
                    trailingValue = tunnel.routedPrefixes.joinToString(),
                    leadingIcon = Icons.AutoMirrored.Rounded.AltRoute,
                    onClick = onSettings,
                )
        }
    }
}

@Composable
private fun MainConnectionStatusText(status: MainConnectionStatus, text: String? = null) {
    Text(
        text ?: stringResource(status.label),
        style = MaterialTheme.typography.labelLarge,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
}

@Composable
private fun MainInfoRow(
    title: String,
    icon: ImageVector? = null,
    onClick: (() -> Unit)? = null,
    value: @Composable () -> Unit,
) {
    MullvadListItem(
        position = Position.Middle,
        onClick = onClick,
        leadingContent = icon?.let { { ListItemLeadingIcon(it) } },
        content = {
            MainRowValueLayout(title = { MainRowTitle(title) }, value = value)
        },
    )
}

@Composable
private fun MainRowTitle(title: String) {
    Text(
        title,
        style = MaterialTheme.typography.titleMedium,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
}

@Composable
private fun MainRowValue(value: String, modifier: Modifier = Modifier) {
    Text(
        value,
        modifier = modifier,
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
internal fun MainConnectionStatus.color() =
    when (this) {
        MainConnectionStatus.Connected -> MaterialTheme.colorScheme.positive
        MainConnectionStatus.Disconnected,
        MainConnectionStatus.Disconnecting,
        MainConnectionStatus.Blocked,
        MainConnectionStatus.Error,
        MainConnectionStatus.Unprotected,
        MainConnectionStatus.WaitingForMullvad -> MaterialTheme.colorScheme.error
        MainConnectionStatus.Paused -> MaterialTheme.colorScheme.paused
        MainConnectionStatus.WaitingForNetwork -> MaterialTheme.colorScheme.onSurfaceVariant
        else -> MaterialTheme.colorScheme.onSurface
    }
