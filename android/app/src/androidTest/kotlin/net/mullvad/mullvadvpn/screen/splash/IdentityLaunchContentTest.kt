package net.mullvad.mullvadvpn.screen.splash

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.onNodeWithText
import de.mannodermaus.junit5.compose.ComposeContext
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import net.mullvad.mullvadvpn.screen.test.createEdgeToEdgeComposeExtension
import net.mullvad.mullvadvpn.screen.test.setContentWithTheme
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@OptIn(ExperimentalTestApi::class)
class IdentityLaunchContentTest {
    @JvmField @RegisterExtension val composeExtension = createEdgeToEdgeComposeExtension()

    @Test
    fun disguiseShowsOnlyItsOwnName() = composeExtension.use {
        show(AppObfuscation.GAME)

        onNodeWithText("Whack-a-mole").assertIsDisplayed()
        onNodeWithText("Krtek", substring = true).assertDoesNotExist()
        onNodeWithText("Mullvad", substring = true, ignoreCase = true).assertDoesNotExist()
    }

    @Test
    fun krtekNamesItsService() = composeExtension.use {
        show(AppObfuscation.HELMET_SKY_BLUE)

        onNodeWithText("Krtek").assertIsDisplayed()
        onNodeWithText("Connecting to Krtek system service...").assertIsDisplayed()
    }

    private fun ComposeContext.show(identity: AppObfuscation) = setContentWithTheme {
        IdentityLaunchContent(identity)
    }
}
