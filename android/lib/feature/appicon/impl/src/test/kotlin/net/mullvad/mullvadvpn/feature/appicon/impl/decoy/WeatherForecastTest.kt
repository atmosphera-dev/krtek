package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class WeatherForecastTest {
    @Test
    fun `today section should only appear when a metric is present`() {
        val temperatureOnly = WeatherForecast(8.0, WeatherCondition.Wmo(2))
        assertFalse(temperatureOnly.hasTodayMetrics())
        assertTrue(temperatureOnly.copy(high = 10.2).hasTodayMetrics())
        assertTrue(temperatureOnly.copy(low = 5.1).hasTodayMetrics())
        assertTrue(temperatureOnly.copy(humidity = 81.0).hasTodayMetrics())
        assertTrue(temperatureOnly.copy(windKmh = 0.0).hasTodayMetrics())
    }

    @Test
    fun `open meteo should use current WMO code and daily measurements`() {
        val expected = WeatherForecast(10.0, WeatherCondition.Wmo(61), 16.0, 6.0, 86.0, 12.0)
        assertEquals(
            expected,
            parseWeatherForecast(openMeteo, WeatherSource.OpenMeteo, TemperatureUnit.Celsius),
        )
        assertEquals(
            expected.copy(temperature = 50.0, high = 60.8, low = 42.8),
            parseWeatherForecast(openMeteo, WeatherSource.Custom, TemperatureUnit.Fahrenheit),
        )
    }

    @Test
    fun `met norway should use compact fields and convert its units`() {
        val body =
            """
            {"properties":{"timeseries":[{"data":{
              "instant":{"details":{"air_temperature":10,"relative_humidity":85,"wind_speed":5}},
              "next_1_hours":{"summary":{"symbol_code":"partlycloudy_night"}}
            }}]}}
            """
        assertEquals(
            WeatherForecast(
                50.0,
                WeatherCondition.Label("Partly cloudy"),
                humidity = 85.0,
                windKmh = 18.0,
            ),
            parseWeatherForecast(body, WeatherSource.MetNorway, TemperatureUnit.Fahrenheit),
        )
    }

    @Test
    fun `met norway should derive the next day range from compact forecast samples`() {
        val body =
            """
            {"properties":{"timeseries":[
              {"time":"2026-12-15T09:00:00Z","data":{"instant":{"details":{"air_temperature":10}}}},
              {"time":"2026-12-15T12:00:00Z","data":{"instant":{"details":{"air_temperature":15}}}},
              {"time":"2026-12-15T21:00:00Z","data":{"instant":{"details":{"air_temperature":5}}}},
              {"time":"2026-12-16T09:00:00Z","data":{"instant":{"details":{"air_temperature":40}}}}
            ]}}
        """
        assertEquals(
            WeatherForecast(10.0, null, high = 15.0, low = 5.0),
            parseWeatherForecast(body, WeatherSource.MetNorway, TemperatureUnit.Celsius),
        )
    }

    @Test
    fun `wttr in should use the first condition and first forecast day`() {
        val body =
            """
            {"current_condition":[{"temp_C":"12","humidity":"60","windspeedKmph":"8",
              "weatherDesc":[{"value":"Overcast"}]}],"weather":[{"maxtempC":"14","mintempC":"9"}]}
            """
        assertEquals(
            WeatherForecast(12.0, WeatherCondition.Label("Overcast"), 14.0, 9.0, 60.0, 8.0),
            parseWeatherForecast(body, WeatherSource.WttrIn, TemperatureUnit.Celsius),
        )
    }

    @Test
    fun `custom JSON should handle requested or explicit temperature units`() {
        val celsius = TemperatureUnit.Celsius
        val expected = WeatherForecast(10.0, WeatherCondition.Label("Fog"))
        val examples =
            listOf(
                """{"temperature":10,"condition":"Fog"}""",
                """{"temp_c":10,"condition":"Fog"}""",
                """{"temp_f":"50","condition":"Fog"}""",
            )
        examples.forEach {
            assertEquals(expected, parseWeatherForecast(it, WeatherSource.Custom, celsius))
        }
        assertEquals(
            expected.copy(high = 15.0, low = 5.0, humidity = 90.0, windKmh = 3.0),
            parseWeatherForecast(
                """{"temp_f":50,"condition":"Fog","high":59,"low":41,"humidity":90,"wind":3}""",
                WeatherSource.Custom,
                celsius,
            ),
        )
    }

    @Test
    fun `invalid readings should not produce a forecast`() {
        for (source in WeatherSource.entries) {
            for (body in listOf("not JSON", "[]", """{"current":[]}""", """{"error":true}""")) {
                assertNull(parseWeatherForecast(body, source, TemperatureUnit.Celsius))
            }
        }
        assertNull(
            parseWeatherForecast(
                """{"temperature":"NaN","condition":"Fog"}""",
                WeatherSource.Custom,
                TemperatureUnit.Celsius,
            )
        )
    }

    private val openMeteo =
        """
        {"current":{"temperature_2m":10,"weather_code":61,"relative_humidity_2m":86,"wind_speed_10m":12},
         "daily":{"temperature_2m_max":[16],"temperature_2m_min":[6]}}
        """
}
