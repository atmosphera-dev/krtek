package net.mullvad.mullvadvpn.talpid

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.ParcelFileDescriptor
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.v2.runEmptyComposeUiTest
import androidx.core.content.getSystemService
import androidx.lifecycle.Lifecycle
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import net.mullvad.mullvadvpn.app.MainActivity
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscationRepository
import net.mullvad.mullvadvpn.lib.grpc.ManagementService
import net.mullvad.mullvadvpn.lib.model.DisconnectReason
import net.mullvad.mullvadvpn.lib.model.PackageName
import net.mullvad.mullvadvpn.lib.model.TunnelState
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.talpid.util.NetworkEvent
import net.mullvad.talpid.util.defaultNetworkEvents
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Assumptions.assumeTrue
import org.junit.jupiter.api.Test
import org.koin.core.context.GlobalContext

@OptIn(ExperimentalTestApi::class)
class WeatherDecoyInstrumentedTest {
    @Test
    fun weatherLauncherShowsForecastOptionsAndRelocksRealSettingsOnStop() = runEmptyComposeUiTest {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val repository =
            AppObfuscationRepository(context.packageManager, PackageName(context.packageName))
        val original = repository.currentAppObfuscation.value
        try {
            instrumentation.runOnMainSync { repository.setAppObfuscation(AppObfuscation.WEATHER) }
            val launcher =
                Intent(Intent.ACTION_MAIN).apply {
                    component = ComponentName(context.packageName, AppObfuscation.WEATHER.className)
                    addCategory(Intent.CATEGORY_LAUNCHER)
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
            ActivityScenario.launch<MainActivity>(launcher).use { scenario ->
                val gear = "decoy-settings-gear"
                awaitTag(gear)
                onNodeWithText(context.getString(R.string.app_name_weather)).assertIsDisplayed()
                onNodeWithTag(gear).performClick()
                onNodeWithText(context.getString(R.string.settings)).assertIsDisplayed()
                val forecast = context.getString(R.string.decoy_forecast_source)
                waitUntil(timeoutMillis = 15_000) {
                    onAllNodes(hasText(forecast)).fetchSemanticsNodes().size == 1
                }
                for (source in
                    listOf(
                        R.string.decoy_open_meteo,
                        R.string.decoy_met_norway,
                        R.string.decoy_wttr_in,
                        R.string.decoy_custom_url,
                    )) {
                    onNodeWithText(context.getString(source)).performScrollTo().assertIsDisplayed()
                }
                onNodeWithTag("decoy-advanced-settings").performScrollTo().performClick()
                awaitTag("wireguard_settings_entry")
                onNodeWithText(context.getString(R.string.settings)).assertIsDisplayed()

                scenario.moveToState(Lifecycle.State.CREATED)
                scenario.moveToState(Lifecycle.State.RESUMED)
                awaitTag(gear)
                onNodeWithText(context.getString(R.string.app_name_weather)).assertIsDisplayed()
            }
        } finally {
            instrumentation.runOnMainSync { repository.setAppObfuscation(original) }
        }
    }

    @Test
    fun disconnectedWeatherRpcForTapObservation() {
        val phase = InstrumentationRegistry.getArguments().getString("weatherTapPhase")
        assumeTrue(phase != null, "TAP observation requires weatherTapPhase")
        val requestedLockdown =
            when (phase) {
                "blocked" -> true
                "positive-control" -> false
                else -> error("TAP observer must select a phase")
            }
        observeWeatherRpc(requestedLockdown)
    }

    private fun observeWeatherRpc(requestedLockdown: Boolean) = withResumedMainActivity {
        val instrument = InstrumentationRegistry.getInstrumentation()
        val lockdown = PartialLockdownSettingsTest { command ->
            val descriptor = instrument.uiAutomation.executeShellCommand(command)
            ParcelFileDescriptor.AutoCloseInputStream(descriptor).bufferedReader().use {
                it.readText().trim()
            }
        }
        val baseline = lockdown.read()
        assertEquals(true, baseline)
        try {
            lockdown.set(requestedLockdown)
            val management = GlobalContext.get().get<ManagementService>()
            runBlocking {
                withTimeout(20_000) {
                    if (management.tunnelState.first() !is TunnelState.Disconnected) {
                        assertTrue(
                            management
                                .disconnect(DisconnectReason.USER_INITIATED_DISCONNECT_BUTTON)
                                .isRight(),
                            "The fixture must explicitly disconnect Mullvad",
                        )
                    }
                    management.tunnelState.first { it is TunnelState.Disconnected }
                    if (!requestedLockdown) awaitPhysicalWeatherDefault(instrument.targetContext)
                    assertEquals(requestedLockdown, lockdown.read())
                    assertTrue(
                        management.fetchWeather("https://10.77.10.1:44317/run24-weather").isLeft(),
                        "The isolated fixture does not serve successful HTTPS",
                    )
                    val after = management.tunnelState.first()
                    assertTrue(
                        after is TunnelState.Disconnected,
                        "Mullvad left Disconnected: ${after.javaClass.simpleName}",
                    )
                }
            }
        } finally {
            lockdown.set(baseline)
        }
    }

    private suspend fun awaitPhysicalWeatherDefault(context: Context) {
        val connectivity = checkNotNull(context.getSystemService<ConnectivityManager>())
        // Disconnected can arrive while Android is still handing the default back to Wi-Fi.
        connectivity.defaultNetworkEvents().first { event ->
            event is NetworkEvent.BlockedStatusChanged &&
                !event.blocked &&
                withContext(Dispatchers.Main) {
                    event.network == connectivity.activeNetwork &&
                        connectivity
                            .getNetworkCapabilities(event.network)
                            ?.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN) == true
                }
        }
    }

    private fun ComposeUiTest.awaitTag(tag: String) {
        waitUntil(timeoutMillis = 15_000) {
            onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().size == 1
        }
    }
}
