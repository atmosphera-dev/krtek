package net.mullvad.mullvadvpn.feature.problemreport.impl

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.text.AnnotatedString
import de.mannodermaus.junit5.compose.ComposeContext
import kotlin.test.assertEquals
import net.mullvad.mullvadvpn.screen.test.createEdgeToEdgeComposeExtension
import net.mullvad.mullvadvpn.screen.test.setContentWithTheme
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@OptIn(ExperimentalTestApi::class)
class ReportProblemScreenTest {
    @JvmField @RegisterExtension val composeExtension = createEdgeToEdgeComposeExtension()

    private var issuesOpened = 0
    private var logsOpened = 0

    @Test
    fun pageWarnsAndHasNothingToFillInOrCopy() = composeExtension.use {
        show(ReportProblemUiState(logCollectingState = LogCollectingState.Success))
        onNode(hasText("GitHub issues are public.") and isHeading()).assertExists()
        onNodeWithText("Never include your account number.").assertExists()
        onNodeWithText("Don’t post logs. They can contain server names and addresses.")
            .assertExists()
        onAllNodes(hasSetTextAction()).assertCountEquals(0)
        assertEquals(listOf(OPEN_ISSUES, VIEW_LOGS), buttonTexts())
    }

    @Test
    fun buttonsOpenTheIssuesAndTheLogs() = composeExtension.use {
        show(ReportProblemUiState(logCollectingState = LogCollectingState.Success))
        onNodeWithText(OPEN_ISSUES).performScrollTo().performClick()
        assertEquals(1 to 0, issuesOpened to logsOpened)
        onNodeWithText(VIEW_LOGS).performScrollTo().performClick()
        assertEquals(1 to 1, issuesOpened to logsOpened)
    }

    @Test
    fun logsAreNamedButDisabledWhileTheyAreCollected() = composeExtension.use {
        show(ReportProblemUiState(logCollectingState = LogCollectingState.Loading))
        onNodeWithContentDescription(VIEW_LOGS).assertIsNotEnabled()
        onNodeWithText(OPEN_ISSUES).assertIsEnabled()
    }

    @Test
    fun failedCollectionIsNamedInPlaceOfTheButton() = composeExtension.use {
        show(ReportProblemUiState(logCollectingState = LogCollectingState.Failed))
        onNodeWithText("Krtek couldn’t collect the logs.").assertExists()
        onNodeWithText(VIEW_LOGS).assertDoesNotExist()
        onNodeWithText(OPEN_ISSUES).assertIsEnabled()
    }

    @Test
    fun addressIsShownWithoutABrowser() = composeExtension.use {
        show(ReportProblemUiState(fallbackUrl = "https://example.test/issues"))
        onNodeWithText("https://example.test/issues").assertExists()
    }

    private fun ComposeContext.show(state: ReportProblemUiState) = setContentWithTheme {
        ReportProblemScreen(
            state = state,
            onOpenIssues = { issuesOpened++ },
            onNavigateToViewLogs = { logsOpened++ },
            onBackClick = {},
        )
    }

    /** The buttons with a text, from top to bottom. */
    private fun ComposeContext.buttonTexts(): List<String> =
        onAllNodes(
                SemanticsMatcher.keyIsDefined(SemanticsActions.OnClick) and
                    SemanticsMatcher.keyIsDefined(SemanticsProperties.Text)
            )
            .fetchSemanticsNodes()
            .map {
                it.config[SemanticsProperties.Text].joinToString(transform = AnnotatedString::text)
            }

    private companion object {
        const val OPEN_ISSUES = "Open Krtek’s issues on GitHub"
        const val VIEW_LOGS = "View app logs"
    }
}
