package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

sealed interface WeatherLocation {
    data object PermissionRequired : WeatherLocation

    data object Unavailable : WeatherLocation

    data class Coordinates(val latitude: Double, val longitude: Double) : WeatherLocation
}

fun interface DecoyWeatherLocation {
    fun read(): WeatherLocation
}

internal sealed interface WeatherResult {
    data object Loading : WeatherResult

    data object PermissionRequired : WeatherResult

    data object UnableToFetch : WeatherResult

    data class Ready(val forecast: WeatherForecast, val unit: TemperatureUnit) : WeatherResult
}

internal class WeatherFetcher(
    private val location: () -> WeatherLocation,
    private val request: suspend (String) -> String?,
) {
    suspend fun fetch(settings: DecoySettings): WeatherResult =
        when (val sample = location()) {
            WeatherLocation.PermissionRequired -> WeatherResult.PermissionRequired
            WeatherLocation.Unavailable -> WeatherResult.UnableToFetch
            is WeatherLocation.Coordinates -> fetchAt(sample, settings)
        }

    private suspend fun fetchAt(
        sample: WeatherLocation.Coordinates,
        settings: DecoySettings,
    ): WeatherResult {
        val source = settings.weatherSource
        val unit = settings.temperatureUnit
        val forecast =
            source
                .forecastUri(
                    sample.latitude,
                    sample.longitude,
                    unit,
                    settings.customWeatherTemplate,
                )
                ?.let { request(it.toASCIIString()) }
                ?.let { parseWeatherForecast(it, source, unit) }
        return forecast?.let { WeatherResult.Ready(it, unit) } ?: WeatherResult.UnableToFetch
    }
}
