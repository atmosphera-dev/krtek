package net.mullvad.mullvadvpn.lib.pushnotification.ranges

import app.cash.turbine.test
import io.mockk.every
import io.mockk.mockk
import kotlin.test.assertEquals
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.lib.model.LocalNetworkStatus
import net.mullvad.mullvadvpn.lib.model.Notification
import net.mullvad.mullvadvpn.lib.model.NotificationChannelId
import net.mullvad.mullvadvpn.lib.model.NotificationId
import net.mullvad.mullvadvpn.lib.model.NotificationUpdate
import net.mullvad.mullvadvpn.lib.model.UnprotectedReason
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository
import net.mullvad.mullvadvpn.lib.ui.resource.R
import org.junit.jupiter.api.Test

class RangesUnprotectedNotificationProviderTest {
    private val status = MutableStateFlow<LocalNetworkStatus?>(null)
    private val channel = NotificationChannelId("test_channel")
    private val provider =
        RangesUnprotectedNotificationProvider(
            mockk<SettingsRepository> { every { localNetworkStatus } returns status },
            channel,
        )

    private fun sample(reason: UnprotectedReason?) =
        mockk<LocalNetworkStatus> { every { unprotected } returns reason }

    @Test
    fun `should notify once per loss and take it back when the ranges are held again`() = runTest {
        val id = NotificationId(4)
        provider.notifications.test {
            assertEquals(NotificationUpdate.Cancel(id), awaitItem())
            for (reason in UnprotectedReason.entries) {
                status.value = sample(reason)
                val shown = Notification.RangesUnprotected(channel, reason)
                assertEquals(NotificationUpdate.Notify(id, shown), awaitItem())
                status.value = sample(reason)
                expectNoEvents()
            }
            status.value = sample(null)
            assertEquals(NotificationUpdate.Cancel(id), awaitItem())
        }
    }

    @Test
    fun `should give each reason its own short text`() {
        assertEquals(
            listOf(
                R.string.ranges_unprotected_interrupted_short,
                R.string.ranges_unprotected_other_vpn_short,
                R.string.ranges_unprotected_permission_short,
            ),
            UnprotectedReason.entries.map { it.shortText() },
        )
    }
}
