package net.mullvad.mullvadvpn.screen.test

import androidx.activity.ComponentActivity
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.text.TextLayoutResult
import androidx.core.view.WindowCompat
import androidx.test.core.app.ActivityScenario
import de.mannodermaus.junit5.compose.ComposeContext
import de.mannodermaus.junit5.compose.createAndroidComposeExtension
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme

fun ComposeContext.setContentWithTheme(content: @Composable () -> Unit) {
    setContent { AppTheme { content() } }
}

fun SemanticsNodeInteraction.renderedTextColor(): Color {
    val layouts = mutableListOf<TextLayoutResult>()
    performSemanticsAction(SemanticsActions.GetTextLayoutResult) { action ->
        check(action(layouts))
    }
    return layouts.single().layoutInput.style.color
}

@ExperimentalTestApi
fun createEdgeToEdgeComposeExtension() =
    createAndroidComposeExtension(
        activityClass = ComponentActivity::class.java,
        scenarioSupplier = {
            ActivityScenario.launch(ComponentActivity::class.java).onActivity {
                WindowCompat.setDecorFitsSystemWindows(it.window, false)
            }
        },
    )
