package net.mullvad.mullvadvpn.feature.appinfo.impl

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.onNodeWithText
import de.mannodermaus.junit5.compose.ComposeContext
import io.mockk.MockKAnnotations
import net.mullvad.mullvadvpn.feature.appinfo.impl.changelog.ChangelogScreen
import net.mullvad.mullvadvpn.feature.appinfo.impl.changelog.ChangelogUiState
import net.mullvad.mullvadvpn.screen.test.createEdgeToEdgeComposeExtension
import net.mullvad.mullvadvpn.screen.test.setContentWithTheme
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@OptIn(ExperimentalTestApi::class)
class ChangelogScreenTest {
    @JvmField @RegisterExtension val composeExtension = createEdgeToEdgeComposeExtension()

    @BeforeEach
    fun setup() {
        MockKAnnotations.init(this)
    }

    private fun ComposeContext.initScreen(state: ChangelogUiState, onBackClick: () -> Unit = {}) {
        setContentWithTheme { ChangelogScreen(state = state, onBackClick = onBackClick) }
    }

    @Test
    fun showsVersionAndNonInteractiveEntries() = composeExtension.use {
        initScreen(
            ChangelogUiState(
                changes = listOf("Network tools: Check DNS and run Ping.", "An untitled change."),
                version = CHANGELOG_VERSION,
            )
        )

        onNodeWithText("Version $CHANGELOG_VERSION").assertExists()
        onNodeWithText("Network tools").assertHasNoClickAction()
        onNodeWithText("Check DNS and run Ping.").assertHasNoClickAction()
        onNodeWithText("An untitled change.").assertHasNoClickAction()
        onNodeWithText("Network tools: Check DNS and run Ping.").assertDoesNotExist()
        onNodeWithText("\u2022").assertDoesNotExist()
    }

    @Test
    fun showsEmptyChangelogUnderVersion() = composeExtension.use {
        initScreen(ChangelogUiState(changes = emptyList(), version = CHANGELOG_VERSION))

        onNodeWithText("Version $CHANGELOG_VERSION").assertExists()
        onNodeWithText("No changelog was added for this version").assertExists()
    }

    companion object {
        private const val CHANGELOG_VERSION = "1234.5"
    }
}
