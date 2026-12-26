package net.mullvad.mullvadvpn.lib.usecase.inappnotification

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import net.mullvad.mullvadvpn.lib.model.InAppNotification
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository

class RangesUnprotectedNotificationUseCase(private val settingsRepository: SettingsRepository) :
    InAppNotificationUseCase {
    override operator fun invoke(): Flow<InAppNotification?> =
        settingsRepository.localNetworkStatus
            .map { status -> status?.unprotected?.let(InAppNotification::RangesUnprotected) }
            .distinctUntilChanged()
}
