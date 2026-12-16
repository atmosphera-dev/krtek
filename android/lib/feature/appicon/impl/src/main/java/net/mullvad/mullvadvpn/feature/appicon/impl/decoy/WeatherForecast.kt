package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import java.time.Duration
import java.time.Instant
import java.time.format.DateTimeParseException
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.intOrNull

internal sealed interface WeatherCondition {
    data class Wmo(val code: Int) : WeatherCondition

    data class Label(val text: String) : WeatherCondition
}

internal data class WeatherForecast(
    val temperature: Double,
    val condition: WeatherCondition?,
    val high: Double? = null,
    val low: Double? = null,
    val humidity: Double? = null,
    val windKmh: Double? = null,
)

internal fun parseWeatherForecast(
    body: String,
    source: WeatherSource,
    unit: TemperatureUnit,
): WeatherForecast? {
    val root = parseWeatherJson(body) ?: return null
    return when (source) {
        WeatherSource.OpenMeteo -> parseOpenMeteo(root, unit, unit)
        WeatherSource.MetNorway -> parseMetNorway(root, unit)
        WeatherSource.WttrIn -> parseWttrIn(root, unit)
        WeatherSource.Custom ->
            if ("current" in root) parseOpenMeteo(root, unit, TemperatureUnit.Celsius)
            else parseCustomWeather(root, unit)
    }
}

private fun parseWeatherJson(body: String): JsonObject? =
    try {
        Json.parseToJsonElement(body) as? JsonObject
    } catch (_: SerializationException) {
        null
    }

private fun parseOpenMeteo(
    root: JsonObject,
    unit: TemperatureUnit,
    defaultResponseUnit: TemperatureUnit,
): WeatherForecast? {
    val current = root.objectAt("current")
    val daily = root.objectAt("daily")
    val currentUnits = root.objectAt("current_units")
    val dailyUnits = root.objectAt("daily_units")
    val temperature = current?.numberAt("temperature_2m")
    val weatherCode = (current?.get("weather_code") as? JsonPrimitive)?.intOrNull
    if (current == null || temperature == null || weatherCode == null) return null
    val responseUnit = currentUnits.responseUnit("temperature_2m", defaultResponseUnit)
    return WeatherForecast(
        temperature = convertTemperature(temperature, responseUnit, unit),
        condition = WeatherCondition.Wmo(weatherCode),
        high = daily.dailyTemperature("temperature_2m_max", dailyUnits, responseUnit, unit),
        low = daily.dailyTemperature("temperature_2m_min", dailyUnits, responseUnit, unit),
        humidity = current.numberAt("relative_humidity_2m"),
        windKmh =
            current.numberAt("wind_speed_10m")?.let {
                windToKmh(it, currentUnits?.textAt("wind_speed_10m"))
            },
    )
}

private fun parseMetNorway(root: JsonObject, unit: TemperatureUnit): WeatherForecast? {
    val series = root.objectAt("properties")?.get("timeseries") as? JsonArray
    val first = series?.firstOrNull() as? JsonObject
    val data = first?.objectAt("data")
    val details = data?.objectAt("instant")?.objectAt("details")
    val temperature = details?.numberAt("air_temperature")
    if (data == null || details == null || temperature == null) return null
    val range = metNorwayTemperatureRange(series, first)
    return WeatherForecast(
        temperature = convertTemperature(temperature, TemperatureUnit.Celsius, unit),
        condition = metNorwayCondition(data),
        high = range?.endInclusive?.let { convertTemperature(it, TemperatureUnit.Celsius, unit) },
        low = range?.start?.let { convertTemperature(it, TemperatureUnit.Celsius, unit) },
        humidity = details.numberAt("relative_humidity"),
        windKmh = details.numberAt("wind_speed")?.let { windToKmh(it, "m/s") },
    )
}

// Compact omits the aggregated min/max fields. Use the model samples for the next day.
private fun metNorwayTemperatureRange(
    series: JsonArray?,
    first: JsonObject?,
): ClosedRange<Double>? {
    val start = first?.forecastTime() ?: return null
    val end = start.plus(Duration.ofDays(1))
    val samples =
        series.orEmpty().mapNotNull { entry ->
            val row = entry as? JsonObject
            val time = row?.forecastTime()
            if (time != null && time >= start && time < end) {
                row.objectAt("data")
                    ?.objectAt("instant")
                    ?.objectAt("details")
                    ?.numberAt("air_temperature")
            } else {
                null
            }
        }
    return if (samples.size < 2) null else samples.min()..samples.max()
}

private fun JsonObject.forecastTime(): Instant? =
    try {
        textAt("time")?.let(Instant::parse)
    } catch (_: DateTimeParseException) {
        null
    }

private fun metNorwayCondition(data: JsonObject): WeatherCondition.Label? {
    val period = data.objectAt("next_1_hours") ?: data.objectAt("next_6_hours") ?: return null
    val code = period.objectAt("summary")?.textAt("symbol_code")?.substringBefore('_')
    val label =
        when (code) {
            "clearsky" -> "Clear sky"
            "fair" -> "Mainly clear"
            "partlycloudy" -> "Partly cloudy"
            "cloudy" -> "Overcast"
            "fog" -> "Fog"
            else -> metNorwayPrecipitation(code.orEmpty())
        }
    return label?.let(WeatherCondition::Label)
}

private fun metNorwayPrecipitation(code: String): String? =
    when {
        "thunder" in code -> "Thunderstorm"
        "sleet" in code -> "Sleet"
        "snowshowers" in code -> "Snow showers"
        "snow" in code -> "Snow"
        "rainshowers" in code -> "Rain showers"
        "rain" in code -> "Rain"
        else -> null
    }

private fun parseWttrIn(root: JsonObject, unit: TemperatureUnit): WeatherForecast? {
    val current = root.firstObjectAt("current_condition")
    val daily = root.firstObjectAt("weather")
    val temperature = current.celsiusAt("temp_C", unit)
    if (current == null || temperature == null) return null
    return WeatherForecast(
        temperature = temperature,
        condition =
            current.firstObjectAt("weatherDesc")?.textAt("value")?.let(WeatherCondition::Label),
        high = daily.celsiusAt("maxtempC", unit),
        low = daily.celsiusAt("mintempC", unit),
        humidity = current.numberAt("humidity"),
        windKmh = current.numberAt("windspeedKmph"),
    )
}

private fun parseCustomWeather(root: JsonObject, unit: TemperatureUnit): WeatherForecast? {
    val unspecified = root.numberAt("temperature")
    val celsius = root.numberAt("temp_c")
    val fahrenheit = root.numberAt("temp_f")
    val measurement =
        when {
            unspecified != null -> unspecified to unit
            celsius != null -> celsius to TemperatureUnit.Celsius
            fahrenheit != null -> fahrenheit to TemperatureUnit.Fahrenheit
            else -> null
        }
    val condition = root.textAt("condition")
    if (measurement == null || condition == null) return null
    val (temperature, responseUnit) = measurement
    return WeatherForecast(
        temperature = convertTemperature(temperature, responseUnit, unit),
        condition = WeatherCondition.Label(condition),
        high = root.numberAt("high")?.let { convertTemperature(it, responseUnit, unit) },
        low = root.numberAt("low")?.let { convertTemperature(it, responseUnit, unit) },
        humidity = root.numberAt("humidity"),
        windKmh = root.numberAt("wind"),
    )
}

private fun JsonObject.objectAt(key: String): JsonObject? = this[key] as? JsonObject

private fun JsonObject.firstObjectAt(key: String): JsonObject? =
    (this[key] as? JsonArray)?.firstOrNull() as? JsonObject

private fun JsonObject.numberAt(key: String): Double? = this[key].finiteNumber()

private fun JsonElement?.finiteNumber(): Double? =
    (this as? JsonPrimitive)?.doubleOrNull?.takeIf(Double::isFinite)

private fun JsonObject.textAt(key: String): String? =
    (this[key] as? JsonPrimitive)?.takeIf { it.isString }?.content?.takeIf(String::isNotBlank)

private fun JsonObject?.celsiusAt(key: String, unit: TemperatureUnit): Double? =
    this?.numberAt(key)?.let { convertTemperature(it, TemperatureUnit.Celsius, unit) }

private fun JsonObject?.dailyTemperature(
    key: String,
    units: JsonObject?,
    defaultResponseUnit: TemperatureUnit,
    unit: TemperatureUnit,
): Double? =
    (this?.get(key) as? JsonArray)?.firstOrNull().finiteNumber()?.let {
        convertTemperature(it, units.responseUnit(key, defaultResponseUnit), unit)
    }

private fun JsonObject?.responseUnit(key: String, default: TemperatureUnit): TemperatureUnit =
    when (this?.textAt(key)) {
        "\u00B0C" -> TemperatureUnit.Celsius
        "\u00B0F" -> TemperatureUnit.Fahrenheit
        else -> default
    }

private fun windToKmh(value: Double, unit: String?): Double? =
    when (unit) {
        null,
        "km/h" -> value
        "m/s" -> value * METERS_PER_SECOND_TO_KMH
        "mph" -> value * MILES_PER_HOUR_TO_KMH
        "kn" -> value * KNOTS_TO_KMH
        else -> null
    }

private fun convertTemperature(
    value: Double,
    from: TemperatureUnit,
    to: TemperatureUnit,
): Double =
    when {
        from == to -> value
        from == TemperatureUnit.Celsius -> value * FAHRENHEIT_SCALE + FAHRENHEIT_OFFSET
        else -> (value - FAHRENHEIT_OFFSET) / FAHRENHEIT_SCALE
    }

private const val METERS_PER_SECOND_TO_KMH = 3.6
private const val MILES_PER_HOUR_TO_KMH = 1.609344
private const val KNOTS_TO_KMH = 1.852
private const val FAHRENHEIT_SCALE = 1.8
private const val FAHRENHEIT_OFFSET = 32
