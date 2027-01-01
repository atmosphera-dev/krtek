package net.mullvad.mullvadvpn.feature.problemreport.impl

import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import java.text.BreakIterator
import java.util.Locale

/** The text with its first sentence in [style], by the sentence rules of the [locale]. */
internal fun boldFirstSentence(text: String, style: SpanStyle, locale: Locale): AnnotatedString {
    val end = firstSentenceEnd(text, locale)
    return buildAnnotatedString {
        withStyle(style) { append(text.substring(0, end)) }
        append(text.substring(end))
    }
}

private fun firstSentenceEnd(text: String, locale: Locale): Int {
    val sentences = BreakIterator.getSentenceInstance(locale).apply { setText(text) }
    return sentences.next().takeIf { it != BreakIterator.DONE } ?: text.length
}
