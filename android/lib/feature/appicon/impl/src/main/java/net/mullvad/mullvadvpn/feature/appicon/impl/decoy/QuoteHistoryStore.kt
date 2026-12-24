package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import java.io.File
import java.time.LocalDate
import kotlin.random.Random
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer

internal data class DailyQuote(val date: LocalDate, val quote: DecoyQuote)

internal class QuoteHistoryStore(directory: File, private val random: Random = Random.Default) {
    private val file =
        DecoyJsonFile(
            File(directory, "decoy_quote_history.json"),
            MapSerializer(String.serializer(), DecoyQuote.serializer()),
            emptyMap(),
        )

    fun openToday(date: LocalDate, available: () -> List<DecoyQuote>): List<DailyQuote> {
        val key = date.toString()
        return pickIfMissing(date, available) { saved ->
                saved.filterKeys { it < key }.maxByOrNull { it.key }?.value
            }
            .map { (day, quote) -> DailyQuote(LocalDate.parse(day), quote) }
            .filter { !it.date.isAfter(date) }
            .sortedBy(DailyQuote::date)
    }

    // The history starts on the day the app was first opened, so earlier days are picked on demand.
    fun openDayBefore(earliest: DailyQuote, available: () -> List<DecoyQuote>): DailyQuote? {
        val date = earliest.date.minusDays(1)
        val history = pickIfMissing(date, available) { earliest.quote }
        return history[date.toString()]?.let { DailyQuote(date, it) }
    }

    private fun pickIfMissing(
        date: LocalDate,
        available: () -> List<DecoyQuote>,
        neighbor: (Map<String, DecoyQuote>) -> DecoyQuote?,
    ): Map<String, DecoyQuote> = file.update { saved ->
        val key = date.toString()
        if (key in saved) {
            saved
        } else {
            val chosen = randomDailyQuote(available(), neighbor(saved), random)
            if (chosen == null) saved else saved + (key to chosen)
        }
    }
}

internal fun randomDailyQuote(
    available: List<DecoyQuote>,
    neighbor: DecoyQuote?,
    random: Random,
): DecoyQuote? {
    val eligible =
        available.filterNot { it == neighbor }.distinct().ifEmpty { available.distinct() }
    return if (eligible.isEmpty()) null else eligible[random.nextInt(eligible.size)]
}

internal fun shiftQuoteIndex(index: Int, delta: Int, count: Int): Int =
    if (count == 0) -1 else (index + delta).coerceIn(0, count - 1)
