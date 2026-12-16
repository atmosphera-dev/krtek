package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class WeatherSourceTest {
    @Test
    fun `built in services should use rounded coordinates and their declared endpoints`() {
        val expected =
            mapOf(
                WeatherSource.OpenMeteo to
                    "https://api.open-meteo.com/v1/forecast?latitude=40.12&longitude=-73.99" +
                        "&current=temperature_2m,relative_humidity_2m,weather_code,wind_speed_10m" +
                        "&daily=temperature_2m_max,temperature_2m_min&forecast_days=1&timezone=auto" +
                        "&temperature_unit=fahrenheit",
                WeatherSource.MetNorway to
                    "https://api.met.no/weatherapi/locationforecast/2.0/compact?lat=40.12&lon=-73.99",
                WeatherSource.WttrIn to "https://wttr.in/40.12,-73.99?format=j1",
            )
        expected.forEach { (source, url) ->
            assertEquals(
                url,
                source.forecastUri(40.1234, -73.9876, TemperatureUnit.Fahrenheit, "").toString(),
            )
        }
        assertNull(
            WeatherSource.OpenMeteo.forecastUri(Double.NaN, 1.0, TemperatureUnit.Celsius, "")
        )
    }

    @Test
    fun `https templates should accept optional placeholders in path and query`() {
        assertTrue(isValidWeatherTemplate("https://example.com/forecast"))
        val template = "https://example.com:8443/{lat},{lon}?unit={unit}"
        assertTrue(isValidWeatherTemplate(template))
        assertEquals(
            "https://example.com:8443/1.01,-2.35?unit=celsius",
            WeatherSource.Custom.forecastUri(1.005, -2.346, TemperatureUnit.Celsius, template)
                .toString(),
        )
    }

    @Test
    fun `invalid endpoints should be rejected before save or fetch`() {
        val refused =
            listOf(
                "",
                "http://example.com/",
                "file:///elsewhere",
                "https:///forecast",
                "https://example.com:65536/",
                "https://example.com:/",
                "https://name:password@example.com/",
                "https://example.com/?query={unknown}",
                "https://example.com/has whitespace",
                "https://{lat}.example.com/",
                "https://example.com/#not-a-request",
            )
        refused.forEach { template ->
            assertFalse(isValidWeatherTemplate(template), template)
            assertNull(
                WeatherSource.Custom.forecastUri(0.0, 0.0, TemperatureUnit.Celsius, template)
            )
        }
    }
}
