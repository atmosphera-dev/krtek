package net.mullvad.mullvadvpn.talpid

import android.content.ComponentName
import android.content.Intent
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.v2.runEmptyComposeUiTest
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import net.mullvad.mullvadvpn.app.MainActivity
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscationRepository
import net.mullvad.mullvadvpn.lib.model.PackageName
import net.mullvad.mullvadvpn.lib.ui.resource.R
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test

@OptIn(ExperimentalTestApi::class)
class QuoteDecoyInstrumentedTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext

    @Test
    fun previousAndNextChangeTheShownQuoteOnTheFirstDay() = withFirstDayQuotes {
        runEmptyComposeUiTest {
            ActivityScenario.launch<MainActivity>(quoteLauncher()).use {
                val previous = hasText(context.getString(R.string.decoy_previous))
                val next = hasText(context.getString(R.string.next))
                val today = awaitQuoteOtherThan(null)
                onNode(next and hasClickAction()).assertIsNotEnabled()

                onNode(previous and hasClickAction()).assertIsEnabled().performClick()
                val yesterday = awaitQuoteOtherThan(today)
                onNode(previous and hasClickAction()).assertIsEnabled().performClick()
                awaitQuoteOtherThan(yesterday)

                onNode(next and hasClickAction()).assertIsEnabled().performClick()
                awaitQuote(yesterday)
                onNode(next and hasClickAction()).assertIsEnabled().performClick()
                awaitQuote(today)
                onNode(next and hasClickAction()).assertIsNotEnabled()
            }
        }
    }

    private fun quoteLauncher() =
        Intent(Intent.ACTION_MAIN).apply {
            component = ComponentName(context.packageName, AppObfuscation.BROWSER.className)
            addCategory(Intent.CATEGORY_LAUNCHER)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }

    private fun withFirstDayQuotes(test: () -> Unit) {
        val repository =
            AppObfuscationRepository(context.packageManager, PackageName(context.packageName))
        val original = repository.currentAppObfuscation.value
        val files =
            listOf("decoy_quotes.txt", "decoy_quote_history.json").map { name ->
                File(context.filesDir, name)
            }
        val saved = files.map { file -> file.takeIf(File::exists)?.readBytes() }
        try {
            files.forEach(File::delete)
            files.first().writeText(QUOTES.joinToString("\n\n"))
            instrumentation.runOnMainSync { repository.setAppObfuscation(AppObfuscation.BROWSER) }
            test()
        } finally {
            instrumentation.runOnMainSync { repository.setAppObfuscation(original) }
            files.zip(saved).forEach { (file, bytes) ->
                if (bytes == null) file.delete() else file.writeBytes(bytes)
            }
        }
    }

    private fun ComposeUiTest.shownQuotes(): List<String> = QUOTES.filter {
        onAllNodes(hasText(it)).fetchSemanticsNodes().isNotEmpty()
    }

    private fun ComposeUiTest.awaitQuoteOtherThan(quote: String?): String {
        waitUntil(timeoutMillis = 15_000) { shownQuotes().let { it.size == 1 && it[0] != quote } }
        return shownQuotes().single()
    }

    private fun ComposeUiTest.awaitQuote(quote: String) {
        waitUntil(timeoutMillis = 15_000) { shownQuotes() == listOf(quote) }
        assertEquals(listOf(quote), shownQuotes())
    }

    private companion object {
        val QUOTES = listOf("First fixture quote", "Second fixture quote", "Third fixture quote")
    }
}
