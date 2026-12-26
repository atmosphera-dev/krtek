package net.mullvad.mullvadvpn.talpid

import android.Manifest.permission.ACCESS_BACKGROUND_LOCATION
import android.Manifest.permission.ACCESS_COARSE_LOCATION
import android.Manifest.permission.ACCESS_FINE_LOCATION
import android.content.pm.PackageManager
import android.net.VpnService
import android.os.ParcelFileDescriptor
import androidx.test.platform.app.InstrumentationRegistry
import java.util.UUID
import kotlin.test.assertTrue
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import net.mullvad.mullvadvpn.app.MullvadApplication
import net.mullvad.mullvadvpn.feature.lansharing.impl.R
import net.mullvad.mullvadvpn.lib.model.ConnectedWifi
import net.mullvad.mullvadvpn.lib.model.ForwardingAvailability
import net.mullvad.mullvadvpn.lib.model.LocalBypassRule
import net.mullvad.mullvadvpn.lib.model.LocalCidr
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.LocalRuleState
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository
import org.junit.jupiter.api.Test
import org.koin.android.ext.android.getKoin

/** Observe the rendered consumer after external change, with no status read/refresh. */
class LocalNetworkStatusInstrumentedTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val target = instrumentation.targetContext

    private fun shell(command: String): String =
        instrumentation.uiAutomation.executeShellCommand(command).use { fd ->
            ParcelFileDescriptor.AutoCloseInputStream(fd).use {
                it.readBytes().toString(Charsets.UTF_8).trim()
            }
        }

    /** Grants stay: revoking one would kill this process. A staged device already has them. */
    private fun grantMissingLocationAccess() {
        listOf(ACCESS_COARSE_LOCATION, ACCESS_FINE_LOCATION, ACCESS_BACKGROUND_LOCATION)
            .filter { target.checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED }
            .forEach { shell("pm grant ${target.packageName} $it") }
    }

    private fun withVpnConsent(block: () -> Unit) {
        if (VpnService.prepare(target) == null) return block()
        try {
            shell("appops set ${target.packageName} ACTIVATE_VPN allow")
            block()
        } finally {
            shell("appops set ${target.packageName} ACTIVATE_VPN default")
        }
    }

    @Test
    fun externalLocationChangeUpdatesRenderedStatusWithoutRefresh() {
        grantMissingLocationAccess()
        withVpnConsent(::verifyLocationChangeUpdatesRenderedStatus)
    }

    private fun verifyLocationChangeUpdatesRenderedStatus() {
        val location = shell("settings get secure location_mode")
        check(location == "3")
        LocalNetworkEditorInstrumentedTest().withLocalAccessScreen { driver ->
            val repository =
                (target.applicationContext as MullvadApplication)
                    .getKoin()
                    .get<SettingsRepository>()
            runBlocking {
                val original =
                    checkNotNull(
                            withTimeout(10_000) {
                                repository.settingsUpdates.first { it != null }
                            }
                        )
                        .localNetworkAccess
                        .let { checkNotNull(it) }
                assertTrue(
                    LocalNetworkAccess().hasSameConfigurationAs(original),
                    "Preserve unexpected policy",
                )
                driver.clickTag(
                    "local_access_add_rule",
                    target.getString(R.string.local_access_add_rule),
                )
                val known =
                    withTimeout(10_000) {
                            repository.localNetworkStatus.filterNotNull().first {
                                it.currentWifi is ConnectedWifi.Known
                            }
                        }
                        .currentWifi as ConnectedWifi.Known
                driver.clickTag(
                    "local_access_editor_cancel",
                    target.getString(android.R.string.cancel),
                )
                val rule =
                    LocalBypassRule(
                        UUID.randomUUID(),
                        "Krtek live status fixture",
                        true,
                        listOf(checkNotNull(LocalCidr.parse("192.168.240.10/32").getOrNull())),
                        listOf(known.ssid),
                    )
                val configured = LocalNetworkAccess(true, listOf(rule))
                suspend fun forwardingText(): String {
                    // Readiness is asynchronous. ConditionsMet can be replaced before rendering.
                    withTimeout(10_000) {
                        repository.localNetworkStatus.filterNotNull().first { status ->
                            status.forwarding == ForwardingAvailability.Active &&
                                status.rules.any {
                                    it.id == rule.id && it.state == LocalRuleState.Forwarding
                                }
                        }
                    }
                    return target.getString(R.string.local_access_forwarding)
                }
                try {
                    assertTrue(repository.setLocalNetworkAccess(configured, original).isRight())
                    withTimeout(10_000) {
                        repository.settingsUpdates.first {
                            configured.hasSameConfigurationAs(it?.localNetworkAccess)
                        }
                    }
                    driver.requireRenderedText(forwardingText())
                    // Supplemental external fault only. Activity stays visible; no settings
                    // navigation, onResume, Refresh click or status read after the fault. Google
                    // Play services answers it with a warning on top of the app.
                    shell("settings put secure location_mode 0")
                    driver.awaitTextInAppWindow(
                        target.getString(R.string.local_access_location_off)
                    )
                    assertTrue(
                        configured.hasSameConfigurationAs(
                            repository.settingsUpdates.value?.localNetworkAccess
                        )
                    )
                    shell("settings put secure location_mode $location")
                    driver.awaitTextInAppWindow(forwardingText())
                    assertTrue(
                        configured.hasSameConfigurationAs(
                            repository.settingsUpdates.value?.localNetworkAccess
                        )
                    )
                } finally {
                    shell("settings put secure location_mode $location")
                    val current = checkNotNull(repository.settingsUpdates.value?.localNetworkAccess)
                    check(
                        current.hasSameConfigurationAs(original) ||
                            current.hasSameConfigurationAs(configured)
                    ) {
                        "Concurrent configuration retained"
                    }
                    if (!current.hasSameConfigurationAs(original))
                        assertTrue(repository.setLocalNetworkAccess(original, current).isRight())
                    withTimeout(10_000) {
                        repository.settingsUpdates.first {
                            original.hasSameConfigurationAs(it?.localNetworkAccess)
                        }
                    }
                }
            }
        }
    }
}
