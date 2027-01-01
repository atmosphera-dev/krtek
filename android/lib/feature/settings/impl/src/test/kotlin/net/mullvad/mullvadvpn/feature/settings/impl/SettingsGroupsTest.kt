package net.mullvad.mullvadvpn.feature.settings.impl

import androidx.compose.ui.unit.dp
import net.mullvad.mullvadvpn.feature.problemreport.api.ProblemReportNavKey
import net.mullvad.mullvadvpn.lib.model.MultihopMode
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.dimensions.defaultDimensions
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Test

class SettingsGroupsTest {
    private val dimensions = defaultDimensions.copy(sectionSpacing = 31.dp, groupSpacing = 17.dp)

    private val state =
        SettingsUiState(
            appVersion = "2026.12",
            isLoggedIn = true,
            splitTunnelingIsActive = false,
            isSupportedVersion = false,
            isDaitaEnabled = false,
            isPlayBuild = false,
            multihopMode = MultihopMode.WHEN_NEEDED,
            showMigrationGuideNotificationDot = false,
            systemVpnSettingsAvailable = true,
        )

    @Test
    fun `the first group should have no top padding regardless of its heading`() {
        assertEquals(0.dp, settingsSectionTopPadding(index = 0, hasHeading = true, dimensions))
        assertEquals(0.dp, settingsSectionTopPadding(index = 0, hasHeading = false, dimensions))
    }

    @Test
    fun `later groups should use top padding based on their heading`() {
        assertEquals(31.dp, settingsSectionTopPadding(index = 1, hasHeading = true, dimensions))
        assertEquals(17.dp, settingsSectionTopPadding(index = 2, hasHeading = false, dimensions))
    }

    @Test
    fun `report row should open the page with the warning instead of a link`() {
        assertEquals(ProblemReportNavKey, SettingsRow.Report.key)
        assertNull(SettingsRow.Report.url)
    }

    @Test
    fun `logged in users should see the ordered groups and rows`() {
        val groups = settingsGroups(state)
        assertEquals(
            listOf(
                R.string.settings_mullvad_section,
                R.string.settings_wireguard_section,
                R.string.settings_vpn_section,
                R.string.tools_section,
                R.string.settings_application_section,
                null,
            ),
            groups.map { it.heading },
        )
        assertEquals(
            listOf(
                SettingsRow.Mullvad,
                SettingsRow.Daita,
                SettingsRow.Multihop,
                SettingsRow.ApiAccess,
                SettingsRow.WireGuard,
                SettingsRow.SplitDns,
                SettingsRow.SplitTunneling,
                SettingsRow.LocalNetwork,
                SettingsRow.AutoConnect,
                SettingsRow.Ping,
                SettingsRow.DnsCheck,
                SettingsRow.Appearance,
                SettingsRow.Notifications,
                SettingsRow.AppInfo,
                SettingsRow.Report,
                SettingsRow.Faq,
                SettingsRow.Privacy,
            ),
            groups.flatMap { it.rows },
        )
    }

    @Test
    fun `logging out should hide account settings but not active split tunneling`() {
        val loggedOut = state.copy(isLoggedIn = false)
        val groups = settingsGroups(loggedOut)
        assertEquals(R.string.settings_mullvad_section, groups.first().heading)
        val rows = groups.flatMap { it.rows }
        assertEquals(
            listOf(
                SettingsRow.ApiAccess,
                SettingsRow.WireGuard,
                SettingsRow.SplitDns,
                SettingsRow.LocalNetwork,
                SettingsRow.Ping,
                SettingsRow.DnsCheck,
                SettingsRow.Appearance,
                SettingsRow.Notifications,
                SettingsRow.AppInfo,
                SettingsRow.Report,
                SettingsRow.Faq,
                SettingsRow.Privacy,
            ),
            rows,
        )
        val active = settingsGroups(loggedOut.copy(splitTunnelingIsActive = true))
        assertEquals(
            listOf(SettingsRow.SplitTunneling, SettingsRow.LocalNetwork),
            active.single { it.heading == R.string.settings_vpn_section }.rows,
        )
    }

    @Test
    fun `ensure revoked equivalent state retains independent rows without system VPN settings`() {
        val rows =
            settingsGroups(state.copy(isLoggedIn = false, systemVpnSettingsAvailable = false))
                .flatMap { it.rows }
        val independent =
            listOf(SettingsRow.WireGuard, SettingsRow.SplitDns, SettingsRow.LocalNetwork)
        assertEquals(
            independent,
            rows.filter { it in independent },
        )
        assertFalse(SettingsRow.Mullvad in rows)
        assertFalse(SettingsRow.AutoConnect in rows)
        assertFalse(SettingsRow.SplitTunneling in rows)
    }

    @Test
    fun `devices without system VPN settings should omit the lockdown row`() {
        val groups = settingsGroups(state.copy(systemVpnSettingsAvailable = false))
        assertFalse(groups.any { SettingsRow.AutoConnect in it.rows })
    }

    @Test
    fun `the Play build should omit the FAQs and guides link`() {
        val groups = settingsGroups(state.copy(isPlayBuild = true))
        assertFalse(groups.any { SettingsRow.Faq in it.rows })
    }

    @Test
    fun `row values should reflect configured state and omit unavailable values`() {
        val configured =
            state.copy(
                isWireGuardEnabled = true,
                isSplitDnsEnabled = false,
                isSplitTunnelingEnabled = true,
                isLocalNetworkEnabled = false,
            )
        assertEquals(R.string.off, configured.rowValue(SettingsRow.Daita))
        assertEquals(R.string.when_needed, configured.rowValue(SettingsRow.Multihop))
        assertEquals(R.string.on, configured.rowValue(SettingsRow.WireGuard))
        assertEquals(R.string.off, configured.rowValue(SettingsRow.SplitDns))
        assertEquals(R.string.on, configured.rowValue(SettingsRow.SplitTunneling))
        assertEquals(R.string.off, configured.rowValue(SettingsRow.LocalNetwork))
        assertNull(state.rowValue(SettingsRow.WireGuard))
        assertNull(state.rowValue(SettingsRow.SplitDns))
        assertNull(state.rowValue(SettingsRow.AppInfo))
    }
}
