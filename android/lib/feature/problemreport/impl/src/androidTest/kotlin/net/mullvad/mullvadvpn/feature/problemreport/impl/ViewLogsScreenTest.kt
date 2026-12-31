package net.mullvad.mullvadvpn.feature.problemreport.impl

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.test.platform.app.InstrumentationRegistry
import net.mullvad.mullvadvpn.feature.problemreport.impl.viewlogs.ViewLogsScreen
import net.mullvad.mullvadvpn.feature.problemreport.impl.viewlogs.ViewLogsUiState
import net.mullvad.mullvadvpn.lib.common.Lc
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.screen.test.createEdgeToEdgeComposeExtension
import net.mullvad.mullvadvpn.screen.test.setContentWithTheme
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@OptIn(ExperimentalTestApi::class)
class ViewLogsScreenTest {
    @JvmField @RegisterExtension val composeExtension = createEdgeToEdgeComposeExtension()

    @Test
    fun emptyLogReadShowsTheEmptyState() = composeExtension.use {
        setContentWithTheme {
            ViewLogsScreen(Lc.Content(ViewLogsUiState()), onBackClick = {})
        }
        onNodeWithText("View logs").assertExists()
        onNodeWithText("No logs available").assertExists()
        val resources = InstrumentationRegistry.getInstrumentation().targetContext.resources
        onNodeWithContentDescription(resources.getString(R.string.copy)).assertExists()
        // The only actions are Back and Copy: logs should not be easy to share.
        onAllNodes(hasClickAction()).assertCountEquals(2)
    }
}
