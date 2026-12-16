package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.params.ParameterizedTest
import org.junit.jupiter.params.provider.Arguments
import org.junit.jupiter.params.provider.MethodSource

class FirstLineEmphasisTest {
    @ParameterizedTest
    @MethodSource("notes")
    fun `first line emphasis should preserve text and cursor offsets`(
        note: String,
        firstLineEnd: Int,
    ) {
        val emphasis = SpanStyle(fontSize = 24.sp, fontWeight = FontWeight.SemiBold)
        val display = firstLineEmphasisTransformation(emphasis).filter(AnnotatedString(note))
        val expectedStyle =
            if (firstLineEnd == 0) emptyList()
            else listOf(AnnotatedString.Range(emphasis, 0, firstLineEnd))

        assertEquals(note, display.text.text)
        assertEquals(expectedStyle, display.text.spanStyles)
        for (offset in 0..note.length) {
            assertEquals(offset, display.offsetMapping.originalToTransformed(offset))
            assertEquals(offset, display.offsetMapping.transformedToOriginal(offset))
        }
    }

    companion object {
        @JvmStatic
        fun notes() =
            listOf(
                Arguments.of("Field notes", 11),
                Arguments.of("Field notes\nBring a pen", 11),
                Arguments.of("", 0),
                Arguments.of("\nBring a pen", 0),
                Arguments.of("Field notes\r\nBring a pen", 11),
            )
    }
}
