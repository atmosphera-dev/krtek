package net.mullvad.mullvadvpn.feature.settings.impl

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.UriHandler
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.test.platform.app.InstrumentationRegistry
import net.mullvad.mullvadvpn.core.NavKey2
import net.mullvad.mullvadvpn.feature.settings.api.DnsCheckNavKey
import net.mullvad.mullvadvpn.feature.settings.api.PingNavKey
import net.mullvad.mullvadvpn.feature.settings.api.PrivacyPolicyNavKey
import net.mullvad.mullvadvpn.lib.common.toLc
import net.mullvad.mullvadvpn.lib.model.MultihopMode
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.tag.LAZY_LIST_TEST_TAG
import net.mullvad.mullvadvpn.screen.test.createEdgeToEdgeComposeExtension
import net.mullvad.mullvadvpn.screen.test.setContentWithTheme
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@OptIn(ExperimentalTestApi::class)
class SettingsScreenTest {
    @JvmField @RegisterExtension val composeExtension = createEdgeToEdgeComposeExtension()

    @Test
    fun loggedOutToolsOpenTheirOwnDestinations() = composeExtension.use {
        val destinations = mutableListOf<NavKey2>()
        setContentWithTheme {
            SettingsScreen(
                loggedInState().copy(isLoggedIn = false).toLc(),
                { destinations.add(it) },
                {},
            )
        }
        for (label in listOf("Ping", "DNS check")) {
            onNodeWithTag(LAZY_LIST_TEST_TAG).performScrollToNode(hasText(label))
            onNodeWithText(label).performClick()
        }
        assertEquals(listOf(PingNavKey, DnsCheckNavKey), destinations)
    }

    @Test
    fun settingsRowsOpenTheirOwnDestinationsAndBareExternalUrls() = composeExtension.use {
        val destinations = mutableListOf<NavKey2>()
        val uriHandler = RecordingUriHandler()
        setContentWithTheme {
            CompositionLocalProvider(LocalUriHandler provides uriHandler) {
                SettingsScreen(
                    loggedInState().toLc(),
                    onNavigate = { destinations.add(it) },
                    onBack = {},
                )
            }
        }
        val labels =
            listOf(
                "WireGuard settings",
                "Split DNS",
                "Privacy policy",
                "Report a problem",
                "FAQs & Guides",
            )
        onNodeWithText("Krtek").assertDoesNotExist()
        labels.forEach { label ->
            onNodeWithTag(LAZY_LIST_TEST_TAG).performScrollToNode(hasText(label))
            onNodeWithText(label).performClick()
        }
        assertEquals(
            listOf(
                "net.mullvad.mullvadvpn.feature.lansharing.api.WireGuardSettingsNavKey",
                "net.mullvad.mullvadvpn.feature.lansharing.api.SplitDnsNavKey",
                "net.mullvad.mullvadvpn.feature.settings.api.PrivacyPolicyNavKey",
                "net.mullvad.mullvadvpn.feature.problemreport.api.ProblemReportNavKey",
            ),
            destinations.map { it.javaClass.name },
        )
        assertEquals(PrivacyPolicyNavKey(false), destinations[2])
        assertEquals(listOf("https://github.com/atmosphera-dev/krtek/wiki"), uriHandler.opened)
    }

    @Test
    fun privacyPolicyOpensCurrentMullvadPolicy() = composeExtension.use {
        val uriHandler = RecordingUriHandler()
        setContentWithTheme {
            CompositionLocalProvider(LocalUriHandler provides uriHandler) {
                PrivacyPolicyScreen(isPlayBuild = false, onBack = {})
            }
        }
        val label =
            InstrumentationRegistry.getInstrumentation()
                .targetContext
                .getString(R.string.mullvad_privacy_policy_link)
        onNodeWithText(label).performScrollTo().performClick()
        runOnIdle {
            assertEquals(listOf("https://mullvad.net/help/privacy-policy/"), uriHandler.opened)
        }
    }

    private fun loggedInState() =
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

    private class RecordingUriHandler : UriHandler {
        val opened = mutableListOf<String>()

        override fun openUri(uri: String) {
            opened.add(uri)
        }
    }
}
