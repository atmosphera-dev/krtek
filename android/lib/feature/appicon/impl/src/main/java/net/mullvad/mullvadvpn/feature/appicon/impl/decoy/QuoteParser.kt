package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

internal fun parseQuotes(text: String): List<DecoyQuote> = buildList {
    val lines = mutableListOf<String>()
    text.lineSequence().forEach { raw ->
        val line = raw.trim()
        if (line.isEmpty()) {
            quoteEntry(lines)?.let(::add)
            lines.clear()
        } else {
            lines += line
        }
    }
    quoteEntry(lines)?.let(::add)
}

private fun quoteEntry(lines: List<String>): DecoyQuote? =
    when (lines.size) {
        0 -> null
        1 -> DecoyQuote(lines.single())
        else -> DecoyQuote(lines.dropLast(1).joinToString("\n"), lines.last())
    }
