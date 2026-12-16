package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import java.io.File
import java.nio.file.Files
import java.nio.file.NoSuchFileException
import java.nio.file.StandardCopyOption
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

internal class DecoyJsonFile<T>(
    private val file: File,
    private val serializer: KSerializer<T>,
    private val initial: T,
) {
    @Synchronized
    fun read(): T =
        try {
            json.decodeFromString(serializer, Files.readAllBytes(file.toPath()).decodeToString())
        } catch (_: NoSuchFileException) {
            initial
        }

    @Synchronized
    fun update(transform: (T) -> T): T {
        val current = read()
        val replacement = transform(current)
        if (replacement == current) return current

        writeDecoyFile(file, json.encodeToString(serializer, replacement))
        return replacement
    }

    private companion object {
        val json = Json { ignoreUnknownKeys = true }
    }
}

internal fun writeDecoyFile(file: File, value: String) {
    val temp = Files.createTempFile(checkNotNull(file.parentFile).toPath(), ".decoy-", ".part")
    try {
        temp.toFile().outputStream().use { output ->
            output.write(value.encodeToByteArray())
            output.fd.sync()
        }
        Files.move(temp, file.toPath(), StandardCopyOption.ATOMIC_MOVE)
    } finally {
        Files.deleteIfExists(temp)
    }
}

@Serializable
internal enum class DecoyTextSize {
    Small,
    Default,
    Large,
}

@Serializable
internal enum class DecoyFont {
    Sans,
    Serif,
    Monospace,
    Cursive,
}

internal fun decoyTextScale(size: DecoyTextSize): Float =
    when (size) {
        DecoyTextSize.Small -> SMALL_TEXT_SCALE
        DecoyTextSize.Default -> 1f
        DecoyTextSize.Large -> LARGE_TEXT_SCALE
    }

@Serializable
internal data class DecoySettings(
    val textSize: DecoyTextSize = DecoyTextSize.Default,
    val temperatureUnit: TemperatureUnit = TemperatureUnit.Celsius,
    val weatherSource: WeatherSource = WeatherSource.OpenMeteo,
    val customWeatherTemplate: String = "",
    val notesTextSize: DecoyTextSize = DecoyTextSize.Default,
    val notesFont: DecoyFont = DecoyFont.Sans,
    val quoteTextSize: DecoyTextSize = DecoyTextSize.Default,
    val quoteFont: DecoyFont = DecoyFont.Serif,
)

private const val SMALL_TEXT_SCALE = 0.9f
private const val LARGE_TEXT_SCALE = 1.2f

internal class DecoyPreferences(directory: File) {
    private val file =
        DecoyJsonFile(
            File(directory, "decoy_preferences.json"),
            DecoySettings.serializer(),
            DecoySettings(),
        )

    private val latest = MutableStateFlow<DecoySettings?>(null)
    val settings = latest.asStateFlow()
    val operations = Mutex()

    fun read(): DecoySettings = file.read()

    @Synchronized fun load(): DecoySettings = latest.value ?: read().also { latest.value = it }

    @Synchronized
    fun update(transform: (DecoySettings) -> DecoySettings): DecoySettings =
        file.update(transform).also { latest.value = it }
}
