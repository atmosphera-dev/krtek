package net.mullvad.mullvadvpn.feature.login.impl

import androidx.compose.ui.text.AnnotatedString
import net.mullvad.mullvadvpn.lib.common.compose.accountNumberVisualTransformation
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test

class AccountNumberGroupingTest {
    @Test
    fun `should format partial and complete input without trailing spaces`() {
        val formatter = accountNumberVisualTransformation()
        mapOf(
                "" to "",
                "1234" to "1234",
                "12345" to "1234 5",
                "0123456789012345" to "0123 4567 8901 2345",
            )
            .forEach { (raw, formatted) ->
                assertEquals(formatted, formatter.filter(AnnotatedString(raw)).text.text)
            }
    }

    @Test
    fun `should keep only the last four digits in masked history`() {
        val formatter = accountNumberVisualTransformation(showAccount = false, showLastX = 4)
        val transformed = formatter.filter(AnnotatedString("0123456789012345"))
        assertEquals("●●●● ●●●● ●●●● 2345", transformed.text.text)
    }

    @Test
    fun `should map cursor offsets around inserted spaces`() {
        val formatted = accountNumberVisualTransformation().filter(AnnotatedString("12345"))
        val originalOffsets = (0..6).map(formatted.offsetMapping::transformedToOriginal)
        val formattedOffsets = (0..5).map(formatted.offsetMapping::originalToTransformed)
        assertEquals(listOf(0, 1, 2, 3, 4, 4, 5), originalOffsets)
        assertEquals(listOf(0, 1, 2, 3, 4, 6), formattedOffsets)
    }
}
