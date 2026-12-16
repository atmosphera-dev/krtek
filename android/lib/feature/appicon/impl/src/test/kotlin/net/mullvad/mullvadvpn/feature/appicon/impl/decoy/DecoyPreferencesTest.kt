package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import java.io.File
import kotlinx.serialization.SerializationException
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertThrows
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir

class DecoyPreferencesTest {
    @TempDir lateinit var directory: File

    @Test
    fun `provider and changed settings should survive reopening`() {
        val store = DecoyPreferences(directory)
        assertEquals(WeatherSource.OpenMeteo, store.read().weatherSource)
        val updated = store.update {
            it.copy(
                weatherSource = WeatherSource.Custom,
                customWeatherTemplate = "https://example.com/{lat},{lon}",
                textSize = DecoyTextSize.Large,
            )
        }
        assertEquals(updated, DecoyPreferences(directory).read())
        assertTrue(decoyTextScale(DecoyTextSize.Large) > decoyTextScale(DecoyTextSize.Default))
        assertTrue(decoyTextScale(DecoyTextSize.Small) < decoyTextScale(DecoyTextSize.Default))
    }

    @Test
    fun `a malformed settings file should not be silently overwritten`() {
        val file = File(directory, "decoy_preferences.json")
        file.writeText("{")
        assertThrows(SerializationException::class.java) {
            DecoyPreferences(directory).update { it.copy(weatherSource = WeatherSource.MetNorway) }
        }
        assertEquals("{", file.readText())
    }
}
