package net.mullvad.mullvadvpn.feature.problemreport.impl

import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.font.FontWeight
import java.util.Locale
import kotlin.test.assertEquals
import org.junit.jupiter.api.Test

class BoldFirstSentenceTest {
    private val style = SpanStyle(fontWeight = FontWeight.Bold)

    @Test
    fun `only the first of two sentences should be bold`() {
        assertBold("Don’t post logs. ", "They can contain server names.", Locale.ENGLISH)
    }

    @Test
    fun `first sentence should end at a full stop without a space after it`() {
        assertBold("请勿发布日志。", "日志可能包含服务器名称。", Locale.SIMPLIFIED_CHINESE)
    }

    @Test
    fun `single sentence should be bold as a whole`() {
        assertBold("Don’t post logs.", "", Locale.ENGLISH)
    }

    @Test
    fun `empty text should stay empty`() {
        assertEquals("", boldFirstSentence("", style, Locale.ENGLISH).text)
    }

    private fun assertBold(first: String, rest: String, locale: Locale) {
        val result = boldFirstSentence(first + rest, style, locale)
        assertEquals(first + rest, result.text)
        val span = result.spanStyles.single()
        assertEquals(style, span.item)
        assertEquals(first, result.text.substring(span.start, span.end))
    }
}
