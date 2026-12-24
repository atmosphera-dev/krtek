package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import java.io.ByteArrayOutputStream
import java.io.File
import java.time.LocalDate
import kotlin.random.Random
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNotEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir

class QuoteStoreTest {
    @TempDir lateinit var directory: File

    @Test
    fun `kotatsu format should split on blank lines and use only the last line as author`() {
        val source =
            "\r\n Alone  \r\n   \r\n\r\n Quote \r\n Author\r\n\r\n Line one\r\n Line two \r\n Writer\r\n "
        assertEquals(
            listOf(
                DecoyQuote("Alone"),
                DecoyQuote("Quote", "Author"),
                DecoyQuote("Line one\nLine two", "Writer"),
            ),
            parseQuotes(source),
        )
        assertTrue(parseQuotes(" \n\n").isEmpty())
    }

    @Test
    fun `the fallback file should contain all twenty exact two line entries`() {
        val file = File("src/main/assets", QUOTE_FILE).readText()
        assertEquals(20, file.trim().split("\n\n").size)
        assertTrue(file.trim().split("\n\n").all { it.lines().size == 2 })
        assertEquals(
            listOf(
                "Ulysses",
                "Tevye",
                "T. Edison",
                "R.V. Winkle",
                "S. O'Hara",
                "E.A. Poe",
                "K. KONG",
                "FAFHRD",
                "M. MOORCOCK",
                "B. G. GRUFF",
                "PANDORA",
                "L. SKYWALKER",
                "I.JONES",
                "WILE E. COYOTE",
                "F. ASTAIRE",
                "DUMBO",
                "L. Iacocca",
                "H. Ford",
                "G. Kelly",
                "Dr. Livingstone",
            ),
            parseQuotes(file).map(DecoyQuote::author),
        )
    }

    @Test
    fun `quote imports should round trip raw UTF-8 and invalid imports should preserve it`() {
        val store = QuoteStore(directory) { "Initial\nAuthor\n" }
        assertEquals("Initial\nAuthor\n", store.read())
        val incoming = "Imported\r\nAuthor  \r\n\r\nAnother\r\n"
        assertTrue(store.import(incoming.byteInputStream()))
        assertFalse(store.import("  \n  ".byteInputStream()))
        assertFalse(store.import(ByteArray(1024 * 1024 + 1) { 'X'.code.toByte() }.inputStream()))
        assertFalse(store.import(byteArrayOf(0xc3.toByte()).inputStream()))
        val exported = ByteArrayOutputStream().also(store::export)
        assertEquals(incoming, exported.toByteArray().decodeToString())
        assertEquals(
            incoming,
            QuoteStore(directory) { error("Must not seed an existing file") }.read(),
        )
    }

    @Test
    fun `daily picks should persist by date avoid repeats and navigate only saved entries`() {
        val firstDay = LocalDate.of(2026, 12, 10)
        val two = listOf(DecoyQuote("One"), DecoyQuote("Two"))
        val store = QuoteHistoryStore(directory, Random(42))
        val first = store.openToday(firstDay) { two }.single()
        assertTrue(first.quote in two)
        val currentDay = firstDay.plusDays(3)
        val later = store.openToday(currentDay) { two + two }
        assertEquals(listOf(firstDay, currentDay), later.map(DailyQuote::date))
        assertNotEquals(first.quote, later.last().quote)
        assertEquals(later, QuoteHistoryStore(directory).openToday(currentDay) { error("Reroll") })
        assertEquals(listOf(first), store.openToday(firstDay) { error("Reroll") })
        assertEquals(0, shiftQuoteIndex(1, -1, later.size))
        assertEquals(0, shiftQuoteIndex(0, -1, later.size))
        assertEquals(1, shiftQuoteIndex(1, 1, later.size))
        assertEquals(two.first(), randomDailyQuote(listOf(two.first()), two.first(), Random(0)))
    }

    @Test
    fun `the day before the first saved day should get its own saved quote`() {
        val today = LocalDate.of(2026, 12, 10)
        val two = listOf(DecoyQuote("One"), DecoyQuote("Two"))
        val store = QuoteHistoryStore(directory)
        val first = store.openToday(today) { two }.single()
        val before = checkNotNull(store.openDayBefore(first) { two })
        assertEquals(today.minusDays(1), before.date)
        assertNotEquals(first.quote, before.quote)
        assertEquals(before, store.openDayBefore(first) { error("Reroll") })
        assertEquals(
            listOf(before, first),
            QuoteHistoryStore(directory).openToday(today) { error("Reroll") },
        )
        assertNull(store.openDayBefore(before) { emptyList() })
    }
}
