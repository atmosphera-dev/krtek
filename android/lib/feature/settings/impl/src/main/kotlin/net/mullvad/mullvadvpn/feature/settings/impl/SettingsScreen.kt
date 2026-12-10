package net.mullvad.mullvadvpn.feature.settings.impl

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Help
import androidx.compose.material.icons.rounded.AccountTree
import androidx.compose.material.icons.rounded.BugReport
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.ForkRight
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Notifications
import androidx.compose.material.icons.rounded.Palette
import androidx.compose.material.icons.rounded.PowerSettingsNew
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.Storage
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.VpnKey
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.tooling.preview.PreviewParameter
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.dropUnlessResumed
import net.mullvad.mullvadvpn.core.NavKey2
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.feature.anticensorship.api.AntiCensorshipNavKey
import net.mullvad.mullvadvpn.feature.apiaccess.api.ApiAccessNavKey
import net.mullvad.mullvadvpn.feature.appearance.api.AppearanceNavKey
import net.mullvad.mullvadvpn.feature.appinfo.api.AppInfoNavKey
import net.mullvad.mullvadvpn.feature.autoconnect.api.AutoConnectNavKey
import net.mullvad.mullvadvpn.feature.daita.api.DaitaNavKey
import net.mullvad.mullvadvpn.feature.lansharing.api.LocalNetworkSharingNavKey
import net.mullvad.mullvadvpn.feature.lansharing.api.SplitDnsNavKey
import net.mullvad.mullvadvpn.feature.lansharing.api.WireGuardSettingsNavKey
import net.mullvad.mullvadvpn.feature.multihop.api.MultihopNavKey
import net.mullvad.mullvadvpn.feature.notification.api.NotificationSettingsNavKey
import net.mullvad.mullvadvpn.feature.settings.api.PrivacyPolicyNavKey
import net.mullvad.mullvadvpn.feature.settings.api.SettingsNavKey
import net.mullvad.mullvadvpn.feature.splittunneling.api.SplitTunnelingNavKey
import net.mullvad.mullvadvpn.feature.vpnsettings.api.VpnSettingsNavKey
import net.mullvad.mullvadvpn.lib.common.Lc
import net.mullvad.mullvadvpn.lib.common.compose.assureHasDetailPane
import net.mullvad.mullvadvpn.lib.common.compose.createUriHook
import net.mullvad.mullvadvpn.lib.common.compose.dropUnlessResumed
import net.mullvad.mullvadvpn.lib.common.compose.isTv
import net.mullvad.mullvadvpn.lib.common.compose.navigateReplaceIfDetailPane
import net.mullvad.mullvadvpn.lib.model.MultihopMode
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateCloseIconButton
import net.mullvad.mullvadvpn.lib.ui.component.drawVerticalScrollbar
import net.mullvad.mullvadvpn.lib.ui.component.listitem.ExternalLinkListItem
import net.mullvad.mullvadvpn.lib.ui.component.listitem.NavigationListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadCircularProgressIndicatorLarge
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.SectionHeading
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.tag.DAITA_CELL_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.LAZY_LIST_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.MULTIHOP_CELL_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.VPN_SETTINGS_CELL_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaScrollbar
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive
import org.koin.androidx.compose.koinViewModel

private val SettingsMascotHeight = 228.dp

internal enum class SettingsRow(
    val title: Int,
    val icon: ImageVector,
    val key: NavKey2? = null,
    val url: Int? = null,
    val tag: String? = null,
) {
    Mullvad(
        R.string.mullvad_settings,
        Icons.Rounded.Tune,
        VpnSettingsNavKey(),
        tag = VPN_SETTINGS_CELL_TEST_TAG,
    ),
    Daita(R.string.daita, Icons.Rounded.Shield, DaitaNavKey(), tag = DAITA_CELL_TEST_TAG),
    Multihop(
        R.string.multihop,
        Icons.Rounded.ForkRight,
        MultihopNavKey(),
        tag = MULTIHOP_CELL_TEST_TAG,
    ),
    ApiAccess(R.string.settings_api_access, Icons.Rounded.Code, ApiAccessNavKey),
    WireGuard(
        R.string.wireguard_settings_title,
        Icons.Rounded.VpnKey,
        WireGuardSettingsNavKey,
        tag = "wireguard_settings_entry",
    ),
    SplitDns(
        R.string.settings_split_dns,
        Icons.Rounded.Storage,
        SplitDnsNavKey,
        tag = "split_dns_entry",
    ),
    SplitTunneling(R.string.split_tunneling, Icons.Rounded.ForkRight, SplitTunnelingNavKey()),
    LocalNetwork(
        R.string.local_network_sharing,
        Icons.Rounded.AccountTree,
        LocalNetworkSharingNavKey(),
        tag = "local_network_sharing_entry",
    ),
    AutoConnect(
        R.string.auto_connect_and_lockdown_mode,
        Icons.Rounded.PowerSettingsNew,
        AutoConnectNavKey,
    ),
    Appearance(R.string.appearance, Icons.Rounded.Palette, AppearanceNavKey),
    Notifications(
        R.string.settings_notifications,
        Icons.Rounded.Notifications,
        NotificationSettingsNavKey,
    ),
    AppInfo(R.string.app_info, Icons.Rounded.Info, AppInfoNavKey),
    Report(R.string.report_a_problem, Icons.Rounded.BugReport, url = R.string.report_a_problem_url),
    Faq(
        R.string.faqs_and_guides,
        Icons.AutoMirrored.Rounded.Help,
        url = R.string.faqs_and_guides_url,
    ),
    Privacy(R.string.privacy_policy_label, Icons.Rounded.Lock),
}

internal data class SettingsGroup(val heading: Int?, val rows: List<SettingsRow>)

internal fun settingsGroups(state: SettingsUiState, showAutoConnect: Boolean): List<SettingsGroup> =
    buildList {
        add(SettingsGroup(R.string.settings_mullvad_section, mullvadRows(state.isLoggedIn)))
        if (state.isLoggedIn) {
            add(
                SettingsGroup(
                    R.string.settings_wireguard_section,
                    listOf(SettingsRow.WireGuard, SettingsRow.SplitDns),
                )
            )
        }
        val vpnRows = vpnRows(state, showAutoConnect)
        if (vpnRows.isNotEmpty()) add(SettingsGroup(R.string.settings_vpn_section, vpnRows))
        add(
            SettingsGroup(
                R.string.settings_application_section,
                listOf(SettingsRow.Appearance, SettingsRow.Notifications, SettingsRow.AppInfo),
            )
        )
        add(SettingsGroup(null, listOf(SettingsRow.Report, SettingsRow.Faq, SettingsRow.Privacy)))
    }

private fun mullvadRows(loggedIn: Boolean): List<SettingsRow> =
    if (loggedIn)
        listOf(SettingsRow.Mullvad, SettingsRow.Daita, SettingsRow.Multihop, SettingsRow.ApiAccess)
    else listOf(SettingsRow.ApiAccess)

private fun vpnRows(state: SettingsUiState, showAutoConnect: Boolean): List<SettingsRow> =
    buildList {
        if (state.isLoggedIn || state.splitTunnelingIsActive) add(SettingsRow.SplitTunneling)
        if (state.isLoggedIn) {
            add(SettingsRow.LocalNetwork)
            if (showAutoConnect) add(SettingsRow.AutoConnect)
        }
    }

internal fun SettingsUiState.rowValue(row: SettingsRow): Int? =
    when (row) {
        SettingsRow.Daita -> enabledValue(isDaitaEnabled)
        SettingsRow.Multihop ->
            when (multihopMode) {
                MultihopMode.WHEN_NEEDED -> R.string.when_needed
                MultihopMode.ALWAYS -> R.string.always
                MultihopMode.NEVER -> R.string.never
            }
        SettingsRow.WireGuard -> isWireGuardEnabled?.let(::enabledValue)
        SettingsRow.SplitDns -> isSplitDnsEnabled?.let(::enabledValue)
        SettingsRow.SplitTunneling -> isSplitTunnelingEnabled?.let(::enabledValue)
        SettingsRow.LocalNetwork -> isLocalNetworkEnabled?.let(::enabledValue)
        else -> null
    }

private fun enabledValue(enabled: Boolean): Int = if (enabled) R.string.on else R.string.off

@Preview("Loading|Supported|LoggedOut|SplitTunnelingActive")
@Composable
private fun PreviewSettingsScreen(
    @PreviewParameter(SettingsUiStatePreviewParameterProvider::class)
    state: Lc<Unit, SettingsUiState>
) {
    AppTheme { SettingsScreen(state, onNavigate = {}, onBack = {}) }
}

@Composable
fun Settings(navigator: Navigator) {
    val vm = koinViewModel<SettingsViewModel>()
    val state by vm.uiState.collectAsStateWithLifecycle()
    BackHandler(enabled = navigator.screenIsListDetailTargetWidth) {
        navigator.goBackUntil(SettingsNavKey, inclusive = true)
    }
    navigator.assureHasDetailPane<SettingsNavKey>(DaitaNavKey())
    SettingsScreen(
        state = state,
        onNavigate = dropUnlessResumed { key: NavKey2 -> navigateFromSettings(navigator, key) },
        onBack = dropUnlessResumed { navigator.goBackUntil(SettingsNavKey, inclusive = true) },
    )
}

private fun navigateFromSettings(navigator: Navigator, key: NavKey2) {
    if (key is VpnSettingsNavKey && navigator.screenIsListDetailTargetWidth) {
        navigator.navigate(key, AntiCensorshipNavKey())
    } else {
        navigator.navigateReplaceIfDetailPane(key)
    }
}

@Composable
fun SettingsScreen(
    state: Lc<Unit, SettingsUiState>,
    onNavigate: (NavKey2) -> Unit,
    onBack: () -> Unit,
) {
    val showAutoConnect = !isTv()
    ScaffoldWithSmallTopBar(
        appBarTitle = stringResource(R.string.settings),
        navigationIcon = { NavigateCloseIconButton(onBack) },
    ) { modifier ->
        val scroll = rememberLazyListState()
        LazyColumn(
            horizontalAlignment = Alignment.CenterHorizontally,
            contentPadding =
                PaddingValues(
                    start = Dimens.sideMarginNew,
                    end = Dimens.sideMarginNew,
                    bottom = Dimens.groupSpacing,
                ),
            modifier =
                modifier
                    .drawVerticalScrollbar(
                        state = scroll,
                        color = MaterialTheme.colorScheme.onSurface.copy(alpha = AlphaScrollbar),
                    )
                    .testTag(LAZY_LIST_TEST_TAG),
            state = scroll,
        ) {
            item(key = "mascot") { SettingsMascot() }
            when (state) {
                is Lc.Loading -> item { MullvadCircularProgressIndicatorLarge() }
                is Lc.Content ->
                    settingsGroups(state.value, showAutoConnect).forEach { group ->
                        item(key = group.heading ?: "help") {
                            SettingsSection(group, state.value, onNavigate)
                        }
                    }
            }
        }
    }
}

@Composable
private fun SettingsMascot() {
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Image(
            painterResource(R.drawable.settings_mascot_placeholder),
            contentDescription = null,
            modifier = Modifier.fillMaxWidth().height(SettingsMascotHeight),
        )
        Text(
            stringResource(R.string.app_name),
            style = MaterialTheme.typography.headlineLarge,
            color = MaterialTheme.colorScheme.positive,
        )
    }
}

@Composable
private fun SettingsSection(
    group: SettingsGroup,
    state: SettingsUiState,
    onNavigate: (NavKey2) -> Unit,
) {
    Column(
        modifier =
            Modifier.padding(
                top = if (group.heading == null) Dimens.groupSpacing else Dimens.sectionSpacing
            ),
        verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
    ) {
        group.heading?.let { SectionHeading(stringResource(it)) }
        ListGroup { group.rows.forEach { SettingsListItem(it, state, onNavigate) } }
    }
}

@Composable
private fun SettingsListItem(
    row: SettingsRow,
    state: SettingsUiState,
    onNavigate: (NavKey2) -> Unit,
) {
    val title = stringResource(row.title)
    if (row.url != null) {
        ExternalLinkListItem(
            title = title,
            leadingIcon = row.icon,
            leadingIconTint = MaterialTheme.colorScheme.positive,
            position = Position.Middle,
            onClick = LocalUriHandler.current.createUriHook(stringResource(row.url)),
        )
    } else {
        val appInfo = row == SettingsRow.AppInfo
        val key = row.key ?: PrivacyPolicyNavKey(state.isPlayBuild)
        NavigationListItem(
            title = title,
            leadingIcon = row.icon,
            trailingValue = state.rowValue(row)?.let { stringResource(it) },
            subtitle = state.appVersion.takeIf { appInfo },
            subTitleTextDirection = TextDirection.Ltr,
            showNotificationDot = appInfo && state.showMigrationGuideNotificationDot,
            onClick = { onNavigate(key) },
            position = Position.Middle,
            testTag = row.tag,
        )
    }
}
