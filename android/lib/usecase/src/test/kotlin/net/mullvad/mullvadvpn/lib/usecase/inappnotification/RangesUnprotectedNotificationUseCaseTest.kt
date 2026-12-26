package net.mullvad.mullvadvpn.lib.usecase.inappnotification

import app.cash.turbine.test
import io.mockk.every
import io.mockk.mockk
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.lib.model.ConnectedWifi
import net.mullvad.mullvadvpn.lib.model.ForwardingAvailability
import net.mullvad.mullvadvpn.lib.model.InAppNotification
import net.mullvad.mullvadvpn.lib.model.LocalNetworkStatus
import net.mullvad.mullvadvpn.lib.model.UnprotectedReason
import net.mullvad.mullvadvpn.lib.model.WifiUnknownReason
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository
import org.junit.jupiter.api.Test

class RangesUnprotectedNotificationUseCaseTest {
    private val status = MutableStateFlow<LocalNetworkStatus?>(null)
    private val repository =
        mockk<SettingsRepository> { every { localNetworkStatus } returns status }

    private fun sample(revision: ULong, reason: UnprotectedReason?) =
        LocalNetworkStatus(
            revision = revision,
            observerAvailable = true,
            forwarding = ForwardingAvailability.Off,
            currentWifi = ConnectedWifi.Unknown(WifiUnknownReason.Pending),
            rules = emptyList(),
            unprotected = reason,
        )

    @Test
    fun `should warn while ranges are not protected and only then`() = runTest {
        RangesUnprotectedNotificationUseCase(repository)().test {
            assertNull(awaitItem())
            status.value = sample(1u, null)
            status.value = sample(2u, UnprotectedReason.Interrupted)
            assertEquals(
                InAppNotification.RangesUnprotected(UnprotectedReason.Interrupted),
                awaitItem(),
            )
            status.value = sample(3u, UnprotectedReason.OtherVpn)
            assertEquals(
                InAppNotification.RangesUnprotected(UnprotectedReason.OtherVpn),
                awaitItem(),
            )
            status.value = sample(4u, null)
            assertNull(awaitItem())
        }
    }
}
