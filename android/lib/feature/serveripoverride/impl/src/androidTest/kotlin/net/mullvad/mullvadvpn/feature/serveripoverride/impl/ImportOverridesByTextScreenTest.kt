package net.mullvad.mullvadvpn.feature.serveripoverride.impl

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.unit.dp
import net.mullvad.mullvadvpn.feature.serveripoverride.impl.importbytext.ImportOverridesByTextScreen
import net.mullvad.mullvadvpn.lib.ui.tag.SERVER_IP_OVERRIDES_IMPORT_BY_TEXT_IMPORT_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.SERVER_IP_OVERRIDES_TEXT_INPUT_TEST_TAG
import net.mullvad.mullvadvpn.screen.test.createEdgeToEdgeComposeExtension
import net.mullvad.mullvadvpn.screen.test.setContentWithTheme
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@OptIn(ExperimentalTestApi::class)
class ImportOverridesByTextScreenTest {
    @JvmField @RegisterExtension val composeExtension = createEdgeToEdgeComposeExtension()

    @Test
    fun narrowTitleMovesBelowAnUnsqueezedImportAction() = composeExtension.use {
        val draft = mutableStateOf("")
        val busy = mutableStateOf(false)
        val imports = mutableListOf<String>()
        setContentWithTheme {
            Box(Modifier.width(220.dp)) {
                ImportOverridesByTextScreen(
                    snackbarHostState = remember { SnackbarHostState() },
                    onNavigateBack = {},
                    onImportClicked = {
                        imports.add(draft.value)
                        busy.value = true
                    },
                    text = draft.value,
                    onTextChange = { draft.value = it },
                    busy = busy.value,
                )
            }
        }
        val action = onNodeWithTag(SERVER_IP_OVERRIDES_IMPORT_BY_TEXT_IMPORT_BUTTON_TEST_TAG)
        action.assertIsNotEnabled()
        val actionBounds = action.getUnclippedBoundsInRoot()
        val titleBounds = onNodeWithText("Import overrides by text").getUnclippedBoundsInRoot()
        assertTrue(actionBounds.bottom <= titleBounds.top)
        val actionWidth = actionBounds.right - actionBounds.left
        assertTrue(actionWidth >= 48.dp)
        onNodeWithTag(SERVER_IP_OVERRIDES_TEXT_INPUT_TEST_TAG).performTextInput("{}")
        action.assertIsEnabled().performClick()
        action.assertIsNotEnabled()
        val busyBounds = action.getUnclippedBoundsInRoot()
        assertEquals(actionWidth, busyBounds.right - busyBounds.left)
        runOnIdle { assertEquals(listOf("{}"), imports) }
    }
}
