package net.mullvad.mullvadvpn.feature.home.impl.connect

import android.view.KeyEvent
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material3.Text
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.isToggleable
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import net.mullvad.mullvadvpn.lib.ui.component.dialog.TextActionDialog
import net.mullvad.mullvadvpn.lib.ui.component.listitem.ExpandableListItem
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SwitchListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.OutlinedPanel
import net.mullvad.mullvadvpn.lib.ui.tag.EXPAND_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.LIST_ITEM_LEADING_ICON_TEST_TAG
import net.mullvad.mullvadvpn.screen.test.createEdgeToEdgeComposeExtension
import net.mullvad.mullvadvpn.screen.test.setContentWithTheme
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@OptIn(ExperimentalTestApi::class)
class SharedKrtekComponentsTest {
    @JvmField @RegisterExtension val composeExtension = createEdgeToEdgeComposeExtension()

    @Test
    fun wholeRowExpandUsesOneClickTargetAndKeepsTheLeadingIcon() = composeExtension.use {
        val changes = mutableListOf<Boolean>()
        val expanded = mutableStateOf(false)
        setContentWithTheme {
            ExpandableListItem(
                title = "Details",
                isExpanded = expanded.value,
                onCellClicked = {
                    changes += it
                    expanded.value = it
                },
                wholeRowOnly = true,
                leadingIcon = Icons.Rounded.Info,
                testTag = "details",
            )
        }
        onAllNodes(hasClickAction(), useUnmergedTree = true).assertCountEquals(1)
        onNodeWithTag(EXPAND_BUTTON_TEST_TAG, useUnmergedTree = true).assertDoesNotExist()
        onNodeWithTag(LIST_ITEM_LEADING_ICON_TEST_TAG, useUnmergedTree = true).assertExists()
        onNodeWithTag("details").performClick().performClick()
        assertEquals(listOf(true, false), changes)
    }

    @Test
    fun wholeRowSwitchExposesOneToggleAndExplicitOnOffSemantics() = composeExtension.use {
        val checked = mutableStateOf(false)
        setContentWithTheme {
            SwitchListItem(
                title = "WireGuard",
                isToggled = checked.value,
                onCellClicked = { checked.value = it },
                leadingIcon = Icons.Rounded.Info,
                wholeRowToggle = true,
                actionLabel = "Connect",
                testTag = "wireguard",
                subtitle = { Text("Ready") },
            )
        }
        onAllNodes(isToggleable(), useUnmergedTree = true).assertCountEquals(1)
        onNodeWithTag(LIST_ITEM_LEADING_ICON_TEST_TAG, useUnmergedTree = true).assertExists()
        onNodeWithTag("wireguard")
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Switch))
            .assert(
                SemanticsMatcher.expectValue(
                    SemanticsProperties.ContentDescription,
                    listOf("Connect"),
                )
            )
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, "Off"))
            .assertIsOff()
            .performClick()
            .assertIsOn()
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, "On"))
    }

    @Test
    fun textActionDialogKeepsButtonDismissAndSystemDismissSeparate() = composeExtension.use {
        val events = mutableListOf<String>()
        setContentWithTheme {
            TextActionDialog(
                title = "Connection",
                confirmLabel = "Settings",
                dismissLabel = "Retry",
                onConfirm = { events += "settings" },
                onDismiss = { events += "retry" },
                onDismissRequest = { events += "cancel" },
                confirmTestTag = "settings",
                dismissTestTag = "retry",
            ) {
                Text("Permission required")
            }
        }
        onNodeWithText("Permission required").assert(hasAnyAncestor(isDialog()))
        onNodeWithTag("settings").performClick()
        onNodeWithTag("retry").performClick()
        InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
        waitForIdle()
        assertEquals(listOf("settings", "retry", "cancel"), events)
    }

    @Test
    fun outlinedPanelDrawsWarmFillAndOutlineAroundItsContent() = composeExtension.use {
        setContentWithTheme {
            OutlinedPanel(Modifier.size(80.dp).testTag("panel")) {
                Box(Modifier.size(12.dp).testTag("panel-content"))
            }
        }
        onNodeWithTag("panel-content").assert(hasAnyAncestor(hasTestTag("panel")))
        val pixels = onNodeWithTag("panel").captureToImage().toPixelMap()
        assertEquals(0xff14120f.toInt(), pixels[pixels.width / 2, pixels.height / 2].toArgb())
        assertEquals(0xff221f1b.toInt(), pixels[pixels.width / 2, 0].toArgb())
    }
}
