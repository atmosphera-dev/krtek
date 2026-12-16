package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import java.net.URI
import java.net.URISyntaxException
import java.util.Locale
import kotlinx.serialization.Serializable

@Serializable
internal enum class TemperatureUnit(val parameter: String) {
    Celsius("celsius"),
    Fahrenheit("fahrenheit"),
}

@Serializable
internal enum class WeatherSource(private val endpoint: String?) {
    OpenMeteo(
        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}" +
            "&current=temperature_2m,relative_humidity_2m,weather_code,wind_speed_10m" +
            "&daily=temperature_2m_max,temperature_2m_min&forecast_days=1&timezone=auto" +
            "&temperature_unit={unit}"
    ),
    MetNorway("https://api.met.no/weatherapi/locationforecast/2.0/compact?lat={lat}&lon={lon}"),
    WttrIn("https://wttr.in/{lat},{lon}?format=j1"),
    Custom(null);

    fun forecastUri(
        latitude: Double,
        longitude: Double,
        unit: TemperatureUnit,
        customTemplate: String,
    ): URI? {
        if (
            latitude !in -MAX_LATITUDE..MAX_LATITUDE || longitude !in -MAX_LONGITUDE..MAX_LONGITUDE
        ) {
            return null
        }
        return expandWeatherTemplate(endpoint ?: customTemplate, latitude, longitude, unit)
    }
}

internal fun isValidWeatherTemplate(template: String): Boolean =
    expandWeatherTemplate(
        template,
        SAMPLE_LATITUDE,
        SAMPLE_LONGITUDE,
        TemperatureUnit.Fahrenheit,
    ) != null

private const val MAX_LATITUDE = 90.0
private const val MAX_LONGITUDE = 180.0
private const val SAMPLE_LATITUDE = -45.25
private const val SAMPLE_LONGITUDE = -120.75
private const val MAX_HTTPS_PORT = 65535

private fun expandWeatherTemplate(
    template: String,
    latitude: Double,
    longitude: Double,
    unit: TemperatureUnit,
): URI? {
    val authority = template.substringAfter("://", "").substringBefore('/').substringBefore('?')
    if (authority.contains('{') || authority.contains('}')) return null

    val expanded =
        template
            .replace("{lat}", String.format(Locale.ROOT, "%.2f", latitude))
            .replace("{lon}", String.format(Locale.ROOT, "%.2f", longitude))
            .replace("{unit}", unit.parameter)

    return try {
        URI(expanded).takeIf { uri ->
            uri.scheme.equals("https", ignoreCase = true) &&
                uri.host != null &&
                uri.rawUserInfo == null &&
                uri.rawFragment == null &&
                (uri.port == -1 || uri.port in 1..MAX_HTTPS_PORT) &&
                !uri.rawAuthority.endsWith(':')
        }
    } catch (_: URISyntaxException) {
        null
    }
}
