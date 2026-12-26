package net.mullvad.mullvadvpn.feature.deleteaccount.impl.deleteaccountconfirmation

import app.cash.turbine.test
import arrow.core.left
import arrow.core.right
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.every
import io.mockk.mockk
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.lib.common.test.TestCoroutineRule
import net.mullvad.mullvadvpn.lib.model.AccountData
import net.mullvad.mullvadvpn.lib.model.AccountNumber
import net.mullvad.mullvadvpn.lib.model.DeleteAccountError
import net.mullvad.mullvadvpn.lib.model.DeviceState
import net.mullvad.mullvadvpn.lib.repository.AccountRepository
import net.mullvad.mullvadvpn.lib.repository.DeviceRepository
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.ExtendWith

@ExtendWith(TestCoroutineRule::class)
class DeleteAccountConfirmationViewModelTest {

    private val accountNumber = AccountNumber("1234123412341234")
    private val mockDeviceRepository: DeviceRepository = mockk()
    private val mockAccountRepository: AccountRepository = mockk()

    private lateinit var viewModel: DeleteAccountConfirmationViewModel

    @BeforeEach
    fun setUp() {
        every { mockDeviceRepository.deviceState } returns
            MutableStateFlow<DeviceState?>(DeviceState.LoggedIn(accountNumber, mockk()))
        every { mockAccountRepository.accountData } returns MutableStateFlow<AccountData?>(null)

        viewModel = DeleteAccountConfirmationViewModel(mockDeviceRepository, mockAccountRepository)
    }

    @Test
    fun `given the matching number should delete exactly that account`() = runTest {
        // Arrange
        coEvery { mockAccountRepository.deleteAccount(accountNumber) } returns Unit.right()
        viewModel.onAccountInputChanged(accountNumber.value)

        // Act, Assert
        viewModel.uiSideEffect.test {
            viewModel.deleteAccount()
            assertEquals(DeleteAccountConfirmationUiSideEffect.NavigateToComplete, awaitItem())
        }
        coVerify(exactly = 1) { mockAccountRepository.deleteAccount(accountNumber) }
    }

    @Test
    fun `given another number should not delete anything`() = runTest {
        // Act
        viewModel.onAccountInputChanged("4321432143214321")
        viewModel.deleteAccount()

        // Assert
        val error = viewModel.uiState.first { it.verificationError != null }.verificationError
        assertEquals(VerifyAccountError.AccountDoesNotMatch, error)
        coVerify(exactly = 0) { mockAccountRepository.deleteAccount(accountNumber) }
    }

    @Test
    fun `given that the daemon has another account should report a failure`() = runTest {
        // Arrange
        val error = DeleteAccountError.AccountNumberDoesNotMatch
        coEvery { mockAccountRepository.deleteAccount(accountNumber) } returns error.left()
        viewModel.onAccountInputChanged(accountNumber.value)

        // Act, Assert
        viewModel.uiSideEffect.test {
            viewModel.deleteAccount()
            assertEquals(
                DeleteAccountConfirmationUiSideEffect.DeleteAccountFailed(error),
                awaitItem(),
            )
        }
    }
}
