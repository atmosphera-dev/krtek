package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import kotlinx.coroutines.test.runTest
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test

class WeatherFetcherTest {
    @Test
    fun `all sources should stop before the RPC when location is denied or unavailable`() =
        runTest {
            for (source in WeatherSource.entries) {
                val settings = DecoySettings(weatherSource = source)
                val denied = WeatherFetcher({ WeatherLocation.PermissionRequired }) { error(it) }
                val missing = WeatherFetcher({ WeatherLocation.Unavailable }) { error(it) }
                assertEquals(WeatherResult.PermissionRequired, denied.fetch(settings))
                assertEquals(WeatherResult.UnableToFetch, missing.fetch(settings))
            }
        }

    @Test
    fun `all sources should use the same RPC and show the same failure on refusal`() = runTest {
        val requested = mutableListOf<String>()
        val fetcher =
            WeatherFetcher({ WeatherLocation.Coordinates(10.123, -20.567) }) {
                requested += it
                null
            }
        for (source in WeatherSource.entries) {
            assertEquals(
                WeatherResult.UnableToFetch,
                fetcher.fetch(
                    DecoySettings(
                        weatherSource = source,
                        customWeatherTemplate =
                            "https://example.com/?latitude={lat}&longitude={lon}",
                    )
                ),
            )
        }
        assertEquals(4, requested.size)
        assertEquals(
            listOf("api.open-meteo.com", "api.met.no", "wttr.in", "example.com"),
            requested.map { java.net.URI(it).host },
        )
        assertEquals(true, requested.all { "10.12" in it && "-20.57" in it })
    }
}
