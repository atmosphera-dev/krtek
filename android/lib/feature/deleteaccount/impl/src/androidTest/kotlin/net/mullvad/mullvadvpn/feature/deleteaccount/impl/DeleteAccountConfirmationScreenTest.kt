package net.mullvad.mullvadvpn.feature.deleteaccount.impl

import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import net.mullvad.mullvadvpn.feature.deleteaccount.impl.deleteaccountconfirmation.DaysLeftState
import net.mullvad.mullvadvpn.feature.deleteaccount.impl.deleteaccountconfirmation.DeleteAccountConfirmation
import net.mullvad.mullvadvpn.feature.deleteaccount.impl.deleteaccountconfirmation.DeleteAccountConfirmationUiState
import net.mullvad.mullvadvpn.screen.test.createEdgeToEdgeComposeExtension
import net.mullvad.mullvadvpn.screen.test.setContentWithTheme
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@OptIn(ExperimentalTestApi::class, ExperimentalMaterial3Api::class)
class DeleteAccountConfirmationScreenTest {
    @JvmField @RegisterExtension val composeExtension = createEdgeToEdgeComposeExtension()

    @Test
    fun footerKeepsCancelAvailableUntilBusy() = composeExtension.use {
        val state =
            mutableStateOf(DeleteAccountConfirmationUiState(daysLeft = DaysLeftState.NoDaysLeft))
        var cancelCount = 0
        setContentWithTheme {
            DeleteAccountConfirmation(
                state = state.value,
                onAccountInputChanged = {},
                deleteAccount = { state.value = state.value.copy(isLoading = true) },
                onBackClick = { cancelCount++ },
            )
        }

        val cancel = onNodeWithText("Cancel")
        val delete = onNodeWithText("Delete")
        val cancelBounds = cancel.assertIsEnabled().getUnclippedBoundsInRoot()
        val deleteBounds = delete.assertIsEnabled().getUnclippedBoundsInRoot()
        assertEquals(cancelBounds.top, deleteBounds.top)
        assertEquals(cancelBounds.bottom, deleteBounds.bottom)
        assertTrue(cancelBounds.right < deleteBounds.left)

        cancel.performClick()
        runOnIdle { assertEquals(1, cancelCount) }
        delete.performClick()

        cancel.assertIsNotEnabled()
        onNodeWithContentDescription("Show account number").assertIsNotEnabled()
    }
}
