package net.mullvad.mullvadvpn.lib.pushnotification.ranges

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import net.mullvad.mullvadvpn.lib.model.Notification
import net.mullvad.mullvadvpn.lib.model.NotificationChannelId
import net.mullvad.mullvadvpn.lib.model.NotificationId
import net.mullvad.mullvadvpn.lib.model.NotificationUpdate
import net.mullvad.mullvadvpn.lib.pushnotification.NotificationProvider
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository

/** One notification per loss. It goes away when the ranges are held again. */
class RangesUnprotectedNotificationProvider(
    settingsRepository: SettingsRepository,
    channelId: NotificationChannelId,
) : NotificationProvider<Notification.RangesUnprotected> {
    override val notifications: Flow<NotificationUpdate<Notification.RangesUnprotected>> =
        settingsRepository.localNetworkStatus
            .map { it?.unprotected }
            .distinctUntilChanged()
            .map { reason ->
                if (reason == null) NotificationUpdate.Cancel(NOTIFICATION_ID)
                else
                    NotificationUpdate.Notify(
                        NOTIFICATION_ID,
                        Notification.RangesUnprotected(channelId, reason),
                    )
            }

    companion object {
        internal val NOTIFICATION_ID = NotificationId(4)
    }
}
