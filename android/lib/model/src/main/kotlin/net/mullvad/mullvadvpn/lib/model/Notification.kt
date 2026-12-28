package net.mullvad.mullvadvpn.lib.model

import java.time.Duration

sealed interface Notification {
    val actions: List<NotificationAction>
    val ongoing: Boolean
    val channelId: NotificationChannelId

    data class Tunnel(
        override val channelId: NotificationChannelId,
        val state: NotificationTunnelState,
        override val actions: List<NotificationAction.Tunnel>,
        override val ongoing: Boolean,
    ) : Notification

    data class RangesUnprotected(
        override val channelId: NotificationChannelId,
        val reason: UnprotectedReason,
    ) : Notification {
        override val actions: List<NotificationAction> = emptyList()
        override val ongoing: Boolean = false
    }

    data class AccountExpiry(
        override val channelId: NotificationChannelId,
        override val actions: List<NotificationAction.AccountExpiry>,
        val durationUntilExpiry: Duration,
    ) : Notification {
        override val ongoing: Boolean = false
    }
}
