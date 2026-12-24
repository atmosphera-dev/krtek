package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import java.io.File
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.lib.common.test.TestCoroutineRule
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.ExtendWith
import org.junit.jupiter.api.io.TempDir

@OptIn(ExperimentalCoroutinesApi::class)
@ExtendWith(TestCoroutineRule::class)
class DecoyWeatherRetryTest {
    @TempDir lateinit var directory: File

    @Test
    fun `try again should reload settings that failed to load`() = runTest {
        val file = File(directory, "decoy_preferences.json").apply { writeText("{") }
        val dispatcher = UnconfinedTestDispatcher(testScheduler)
        val viewModel =
            DecoyViewModel(
                DecoyPreferences(directory),
                WeatherFetcher({ WeatherLocation.PermissionRequired }) { error(it) },
                dispatcher,
            )
        backgroundScope.launch(dispatcher) { viewModel.uiState.collect {} }
        backgroundScope.launch(dispatcher) { viewModel.observeWeather() }
        assertTrue(viewModel.uiState.value.storageError)

        viewModel.refreshWeather()
        assertTrue(viewModel.uiState.value.storageError)

        file.writeText("{}")
        viewModel.refreshWeather()
        assertFalse(viewModel.uiState.value.storageError)
        assertEquals(WeatherResult.PermissionRequired, viewModel.uiState.value.weather)
    }
}
