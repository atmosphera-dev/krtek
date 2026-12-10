package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import net.mullvad.mullvadvpn.feature.home.impl.connect.connectioninfo.FeatureIndicatorsPanel
import net.mullvad.mullvadvpn.feature.home.impl.connect.connectioninfo.text
import net.mullvad.mullvadvpn.lib.model.FeatureIndicator
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.ui.component.ExpandChevron
import net.mullvad.mullvadvpn.lib.ui.component.listitem.NavigationListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadSwitch
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.tag.CONNECT_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.CONNECT_CARD_HEADER_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.LOCATION_INFO_CONNECTION_IN_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.LOCATION_INFO_CONNECTION_OUT_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.RECONNECT_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.SELECT_LOCATION_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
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
        MainConnectionSwitch(
            title = stringResource(R.string.settings_mullvad_section),
            status = status,
            icon = Icons.Rounded.Security,
            checked = toggle.checked,
            enabled = toggle.action != null,
            tag = CONNECT_BUTTON_TEST_TAG,
            onClick = actions.toggle,
            actionLabel = toggle.action?.let { stringResource(it.label) },
        )
        MainMullvadLocation(state, actions.location)
        if (state.tunnelState.isConnectingOrConnected()) {
            MainInfoRow(
                title = stringResource(R.string.reconnect),
                icon = Icons.Rounded.Refresh,
                onClick = actions.reconnect,
                tag = RECONNECT_BUTTON_TEST_TAG,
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
private fun MainMullvadLocation(state: ConnectUiState, onClick: () -> Unit) {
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
        trailing = {
            MainRowValue(
                value.ifEmpty { stringResource(R.string.none) },
                Modifier.widthIn(max = 128.dp),
            )
        },
    )
    if (expanded && features.isNotEmpty()) {
        FeatureIndicatorsPanel(features, true, { expanded = false }, onNavigate)
    }
}

@Composable
private fun MainDetails(details: ConnectionDetails, expanded: Boolean, onExpand: () -> Unit) {
    MainInfoRow(
        title = stringResource(R.string.connect_panel_connection_details),
        icon = Icons.Rounded.Info,
        onClick = onExpand,
        trailing = { ExpandChevron(isExpanded = expanded) },
        tag = CONNECT_CARD_HEADER_TEST_TAG,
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
            trailing = {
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
    onSettings: () -> Unit,
) {
    val policy = state.policy
    val tunnel = policy?.homeTunnels?.singleOrNull()
    val title = stringResource(R.string.settings_wireguard_section)
    ListGroup {
        MainConnectionSwitch(
            title = title,
            status = status,
            icon = Icons.Rounded.VpnKey,
            checked = tunnel?.enabled == true,
            enabled = tunnel != null && policy.validationError() == null && !state.saving,
            tag = "home_tunnel_enabled",
            onClick = {
                if (policy != null && tunnel != null) onSettingChanged(policy, !tunnel.enabled)
            },
        )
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
private fun MainConnectionSwitch(
    title: String,
    status: MainConnectionStatus,
    icon: ImageVector,
    checked: Boolean,
    enabled: Boolean,
    tag: String,
    onClick: () -> Unit,
    actionLabel: String? = null,
) {
    val switchLabel = stringResource(if (checked) R.string.on else R.string.off)
    MullvadListItem(
        modifier =
            Modifier.testTag(tag)
                .toggleable(value = checked, enabled = enabled, role = Role.Switch) { onClick() }
                .semantics {
                    stateDescription = switchLabel
                    actionLabel?.let { contentDescription = it }
                },
        position = Position.Middle,
        isEnabled = enabled,
        leadingContent = {
            Box(
                Modifier.size(36.dp)
                    .background(MaterialTheme.colorScheme.outlineVariant, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                MainRowIcon(icon)
            }
        },
        content = {
            Column(Modifier.padding(Dimens.smallPadding)) {
                MainRowTitle(title)
                Text(
                    stringResource(status.label),
                    color = status.color(),
                    style = MaterialTheme.typography.labelLarge,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        },
        trailingContent = {
            Box(Modifier.padding(end = Dimens.smallPadding), contentAlignment = Alignment.Center) {
                MullvadSwitch(checked = checked, enabled = enabled, onCheckedChange = null)
            }
        },
    )
}

@Composable
private fun MainInfoRow(
    title: String,
    icon: ImageVector? = null,
    onClick: (() -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
    tag: String? = null,
) {
    MullvadListItem(
        position = Position.Middle,
        testTag = tag,
        onClick = onClick,
        leadingContent =
            icon?.let { { MainRowIcon(it, Modifier.padding(end = Dimens.smallPadding)) } },
        trailingContent =
            trailing?.let { content ->
                { Box(Modifier.padding(end = Dimens.mediumPadding)) { content() } }
            },
        content = {
            Row(
                Modifier.fillMaxWidth().padding(end = Dimens.smallPadding),
                horizontalArrangement = Arrangement.Start,
            ) {
                MainRowTitle(title)
            }
        },
    )
}

@Composable
private fun MainRowIcon(icon: ImageVector, modifier: Modifier = Modifier) {
    Icon(
        icon,
        contentDescription = null,
        modifier = modifier,
        tint = MaterialTheme.colorScheme.positive,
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
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
}

@Composable
internal fun MainConnectionStatus.color() =
    when (this) {
        MainConnectionStatus.Connected -> MaterialTheme.colorScheme.positive
        MainConnectionStatus.Disconnected,
        MainConnectionStatus.Disconnecting,
        MainConnectionStatus.Error -> MaterialTheme.colorScheme.error
        else -> MaterialTheme.colorScheme.onSurface
    }
