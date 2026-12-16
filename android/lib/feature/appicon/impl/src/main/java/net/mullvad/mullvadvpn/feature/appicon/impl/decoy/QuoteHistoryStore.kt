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
        val history = file.update { saved ->
            if (key in saved) {
                saved
            } else {
                val previous = saved.filterKeys { it < key }.maxByOrNull { it.key }?.value
                val chosen = randomDailyQuote(available(), previous, random)
                if (chosen == null) saved else saved + (key to chosen)
            }
        }
        return history
            .map { (day, quote) -> DailyQuote(LocalDate.parse(day), quote) }
            .filter { !it.date.isAfter(date) }
            .sortedBy(DailyQuote::date)
    }
}

internal fun randomDailyQuote(
    available: List<DecoyQuote>,
    previous: DecoyQuote?,
    random: Random,
): DecoyQuote? {
    val eligible =
        available.filterNot { it == previous }.distinct().ifEmpty { available.distinct() }
    return if (eligible.isEmpty()) null else eligible[random.nextInt(eligible.size)]
}

internal fun shiftQuoteIndex(index: Int, delta: Int, count: Int): Int =
    if (count == 0) -1 else (index + delta).coerceIn(0, count - 1)
