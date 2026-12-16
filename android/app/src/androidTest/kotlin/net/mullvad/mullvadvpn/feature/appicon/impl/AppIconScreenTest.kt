package net.mullvad.mullvadvpn.feature.appicon.impl

import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import de.mannodermaus.junit5.compose.ComposeContext
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import net.mullvad.mullvadvpn.lib.common.toLc
import net.mullvad.mullvadvpn.screen.test.createEdgeToEdgeComposeExtension
import net.mullvad.mullvadvpn.screen.test.setContentWithTheme
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@OptIn(ExperimentalTestApi::class)
class AppIconScreenTest {
    @JvmField @RegisterExtension val composeExtension = createEdgeToEdgeComposeExtension()

    @Test
    fun expandedGalleryShowsReturnPathBeforeSelection() = composeExtension.use {
        showGallery()
        onNodeWithText(RETURN_PATH).assertDoesNotExist()

        onNodeWithText("Advanced").performScrollTo().performClick()
        onNodeWithText(
                "The app opens to the screen you choose below instead of the Krtek VPN home screen."
            )
            .performScrollTo()
            .assertIsDisplayed()
        onNodeWithText(RETURN_PATH).performScrollTo().assertIsDisplayed().assert(!hasClickAction())
    }

    @Test
    fun cancellingKeepsSelectionAndExpansion() = composeExtension.use {
        val selections = mutableListOf<AppObfuscation>()
        showGallery(onSelect = { selections.add(it) })
        onNodeWithText("Advanced").performScrollTo().performClick()
        onNodeWithText("Quote of the Day").performScrollTo().performClick()

        onNodeWithText("Switch to Quote of the Day?").assertIsDisplayed()
        onNode(hasText(RETURN_PATH) and hasAnyAncestor(isDialog())).assertIsDisplayed()
        onNodeWithText("Cancel").performClick()

        onNode(isDialog()).assertDoesNotExist()
        onNodeWithText("Quote of the Day").assertIsDisplayed()
        onNodeWithText("Krtek").assertIsSelected()
        runOnIdle { assertEquals(emptyList<AppObfuscation>(), selections) }
    }

    @Test
    fun confirmationAppliesTheDisplayedChoiceOnce() = composeExtension.use {
        val selections = mutableListOf<AppObfuscation>()
        showGallery(current = AppObfuscation.WEATHER, onSelect = { selections.add(it) })
        onNodeWithText("Notes").performScrollTo().performClick()

        onNodeWithText("Switch to Notes?").assertIsDisplayed()
        onNodeWithText(
                "When you reopen the app, you will see Notes instead of the Krtek VPN home screen."
            )
            .assertIsDisplayed()
        runOnIdle { assertEquals(emptyList<AppObfuscation>(), selections) }

        onNodeWithText("Switch to Notes").performClick()

        onNode(isDialog()).assertDoesNotExist()
        runOnIdle { assertEquals(listOf(AppObfuscation.NOTES), selections) }
    }

    @Test
    fun tappingActiveStrongestIconDoesNothing() = composeExtension.use {
        val selections = mutableListOf<AppObfuscation>()
        showGallery(current = AppObfuscation.WEATHER, onSelect = { selections.add(it) })
        onNodeWithText("Weather").performScrollTo().assertIsSelected().performClick()

        onNode(isDialog()).assertDoesNotExist()
        runOnIdle { assertEquals(emptyList<AppObfuscation>(), selections) }
    }

    @Test
    fun defaultHelmetAndLightChoicesApplyInOneTap() = composeExtension.use {
        val selections = mutableListOf<AppObfuscation>()
        showGallery(current = AppObfuscation.WEATHER, onSelect = { selections.add(it) })
        onNodeWithText("Krtek").performClick()
        onNodeWithContentDescription("Flame Red").performScrollTo().performClick()
        onNodeWithText("Ninja Mole").performScrollTo().performClick()

        onNode(isDialog()).assertDoesNotExist()
        runOnIdle {
            assertEquals(
                listOf(
                    AppObfuscation.DEFAULT,
                    AppObfuscation.HELMET_FLAME_RED,
                    AppObfuscation.NINJA,
                ),
                selections,
            )
        }
    }

    @Test
    fun unavailablePendingChoiceIsDiscardedEvenIfItReturns() = composeExtension.use {
        val selections = mutableListOf<AppObfuscation>()
        val state = mutableStateOf(galleryState(AppObfuscation.WEATHER))
        setContentWithTheme {
            AppIconScreen(
                state = state.value.toLc(),
                snackbarHostState = remember { SnackbarHostState() },
                onObfuscationSelected = { selections.add(it) },
                onBackClick = {},
            )
        }
        onNodeWithText("Notes").performScrollTo().performClick()
        onNodeWithText("Switch to Notes?").assertIsDisplayed()

        runOnIdle {
            state.value =
                state.value.copy(
                    availableObfuscations = AppObfuscation.entries - AppObfuscation.NOTES
                )
        }
        onNode(isDialog()).assertDoesNotExist()
        runOnIdle { state.value = galleryState(AppObfuscation.WEATHER) }

        onNode(isDialog()).assertDoesNotExist()
        runOnIdle { assertEquals(emptyList<AppObfuscation>(), selections) }
    }

    private fun ComposeContext.showGallery(
        current: AppObfuscation = AppObfuscation.DEFAULT,
        onSelect: (AppObfuscation) -> Unit = {},
    ) {
        setContentWithTheme {
            AppIconScreen(
                state = galleryState(current).toLc(),
                snackbarHostState = remember { SnackbarHostState() },
                onObfuscationSelected = onSelect,
                onBackClick = {},
            )
        }
    }

    private fun galleryState(current: AppObfuscation) =
        AppIconUiState(
            availableObfuscations = AppObfuscation.entries,
            currentAppObfuscation = current,
        )
}

private const val RETURN_PATH =
    "To get back to Krtek, tap the gear icon in the top right, then tap Advanced settings."
