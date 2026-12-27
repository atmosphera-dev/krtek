package net.mullvad.mullvadvpn.feature.home.impl.connect

import android.net.Uri
import androidx.core.net.toUri
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.WhileSubscribed
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.filterIsInstance
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.merge
import kotlinx.coroutines.flow.onStart
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.feature.applisting.api.ResolveAppListingUseCase
import net.mullvad.mullvadvpn.feature.home.impl.connect.notificationbanner.InAppNotificationController
import net.mullvad.mullvadvpn.lib.common.constant.VIEW_MODEL_STOP_TIMEOUT
import net.mullvad.mullvadvpn.lib.common.util.combine
import net.mullvad.mullvadvpn.lib.common.util.daysLeft
import net.mullvad.mullvadvpn.lib.common.util.withPrev
import net.mullvad.mullvadvpn.lib.model.ActionAfterDisconnect
import net.mullvad.mullvadvpn.lib.model.DeviceState
import net.mullvad.mullvadvpn.lib.model.DisconnectReason
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.PrepareError
import net.mullvad.mullvadvpn.lib.model.TunnelState
import net.mullvad.mullvadvpn.lib.model.WebsiteAuthToken
import net.mullvad.mullvadvpn.lib.model.turnsOnWifiNames
import net.mullvad.mullvadvpn.lib.payment.model.VerificationResult
import net.mullvad.mullvadvpn.lib.repository.AccountRepository
import net.mullvad.mullvadvpn.lib.repository.ChangelogRepository
import net.mullvad.mullvadvpn.lib.repository.ConnectionProxy
import net.mullvad.mullvadvpn.lib.repository.DeviceRepository
import net.mullvad.mullvadvpn.lib.repository.NewDeviceRepository
import net.mullvad.mullvadvpn.lib.repository.PaymentLogic
import net.mullvad.mullvadvpn.lib.repository.RelayListRepository
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository
import net.mullvad.mullvadvpn.lib.repository.UserPreferencesRepository
import net.mullvad.mullvadvpn.lib.repository.VpnPermissionGate
import net.mullvad.mullvadvpn.lib.usecase.ConnectionPathUseCase
import net.mullvad.mullvadvpn.lib.usecase.LastKnownLocationUseCase
import net.mullvad.mullvadvpn.lib.usecase.MultihopGuideMigrationHintUseCase
import net.mullvad.mullvadvpn.lib.usecase.OutOfTimeUseCase
import net.mullvad.mullvadvpn.lib.usecase.SelectedLocationTitleUseCase
import net.mullvad.mullvadvpn.lib.usecase.SystemVpnSettingsAvailableUseCase

@Suppress("LongParameterList", "TooManyFunctions")
class ConnectViewModel(
    private val accountRepository: AccountRepository,
    private val deviceRepository: DeviceRepository,
    relayListRepository: RelayListRepository,
    private val changelogRepository: ChangelogRepository,
    connectionPath: ConnectionPathUseCase,
    inAppNotificationController: InAppNotificationController,
    private val newDeviceRepository: NewDeviceRepository,
    private val userPreferencesRepository: UserPreferencesRepository,
    selectedLocationTitleUseCase: SelectedLocationTitleUseCase,
    private val outOfTimeUseCase: OutOfTimeUseCase,
    private val paymentUseCase: PaymentLogic,
    private val connectionProxy: ConnectionProxy,
    lastKnownLocationUseCase: LastKnownLocationUseCase,
    systemVpnSettingsUseCase: SystemVpnSettingsAvailableUseCase,
    isPlayBuild: Boolean,
    private val resolveAppListing: ResolveAppListingUseCase,
    multihopGuideMigrationHintUseCase: MultihopGuideMigrationHintUseCase,
    private val hasShownNotificationPromptRepository: HasShowNotificationPromptRepository,
    private val settingsRepository: SettingsRepository,
) : ViewModel() {
    private val _uiSideEffect = Channel<UiSideEffect>()
    private val wireGuardSaving = MutableStateFlow(false)
    private val permissionGate =
        VpnPermissionGate(
            connectionProxy::prepare,
            { _uiSideEffect.send(UiSideEffect.NotPrepared(it)) },
            {
                _uiSideEffect.send(
                    UiSideEffect.ConnectError.PermissionDenied(systemVpnSettingsUseCase())
                )
            },
        )
    private val wireGuardState =
        combine(
            settingsRepository.settingsUpdates,
            settingsRepository.homeTunnelStatus,
            combine(wireGuardSaving, permissionGate.launched) { saving, launched ->
                saving || launched
            },
            settingsRepository.vpnLockdown,
            settingsRepository.localNetworkStatus,
        ) { settings, status, saving, lockdown, localStatus ->
            MainWireGuardState(
                settings?.localNetworkAccess,
                status?.state,
                saving,
                lockdown,
                status?.network,
                unprotected = localStatus?.unprotected != null,
            )
        }

    val uiSideEffect =
        merge(
            _uiSideEffect.receiveAsFlow(),
            outOfTimeEffect(),
            revokedDeviceEffect(),
            showNotificationPromptEffect(),
        )

    @OptIn(FlowPreview::class)
    val uiState: StateFlow<ConnectUiState> =
        combine(
                connectionPath(),
                relayListRepository.relayList,
                selectedLocationTitleUseCase(),
                inAppNotificationController.notifications,
                connectionProxy.tunnelState.withPrev(),
                lastKnownLocationUseCase.lastKnownDisconnectedLocation,
                accountRepository.accountData,
                deviceRepository.deviceState.map { it?.displayName() },
                multihopGuideMigrationHintUseCase(),
            ) {
                connectionPath,
                relayList,
                selectedRelayItemTitle,
                notifications,
                (tunnelState, prevTunnelState),
                lastKnownDisconnectedLocation,
                accountData,
                deviceName,
                showMigrationGuideNotificationDot ->
                ConnectUiState(
                    internetLocation =
                        when (tunnelState) {
                            is TunnelState.Disconnected ->
                                tunnelState.location ?: lastKnownDisconnectedLocation

                            is TunnelState.Connecting -> tunnelState.location
                            is TunnelState.Connected -> tunnelState.location
                            is TunnelState.Disconnecting ->
                                when (tunnelState.actionAfterDisconnect) {
                                    ActionAfterDisconnect.Nothing -> lastKnownDisconnectedLocation
                                    ActionAfterDisconnect.Block -> lastKnownDisconnectedLocation
                                    // Keep the previous connected location when reconnecting, after
                                    // this state we will reach Connecting with the new relay
                                    // location
                                    ActionAfterDisconnect.Reconnect -> prevTunnelState?.location()
                                }

                            is TunnelState.Error -> lastKnownDisconnectedLocation
                        },
                    selectedRelayItemTitle =
                        if (tunnelState is TunnelState.Disconnected) {
                            selectedRelayItemTitle
                        } else {
                            null
                        },
                    tunnelState = tunnelState,
                    hops = connectionPath,
                    locations = relayList.flatMap { it.cities }.map { it.latLong },
                    inAppNotification = notifications.firstOrNull(),
                    deviceName = deviceName,
                    daysLeftUntilExpiry = accountData?.expiryDate?.daysLeft(),
                    isPlayBuild = isPlayBuild,
                    showMigrationGuideNotificationDot = showMigrationGuideNotificationDot,
                )
            }
            .let { base ->
                combine(base, wireGuardState) { state, wireGuard ->
                    state.copy(wireGuard = wireGuard)
                }
            }
            .onStart {
                viewModelScope.launch {
                    accountRepository.refreshAccountData(ignoreTimeout = false)
                }
            }
            .stateIn(
                viewModelScope,
                SharingStarted.WhileSubscribed(VIEW_MODEL_STOP_TIMEOUT),
                ConnectUiState.INITIAL,
            )

    init {
        addCloseable(permissionGate)
        viewModelScope.launch {
            if (paymentUseCase.verifyPurchases().getOrNull() is VerificationResult.Success) {
                accountRepository.refreshAccountData()
            }
        }
        viewModelScope.launch { deviceRepository.updateDevice() }
    }

    fun onDisconnectClick() {
        permissionGate.cancel()
        viewModelScope.launch {
            connectionProxy.disconnect(DisconnectReason.USER_INITIATED_DISCONNECT_BUTTON).onLeft {
                _uiSideEffect.send(UiSideEffect.ConnectError.Generic)
            }
        }
    }

    fun onWireGuardChanged(expected: LocalNetworkAccess, enabled: Boolean) {
        if (!enabled) permissionGate.cancel()
        if (
            wireGuardSaving.value ||
                expected != settingsRepository.settingsUpdates.value?.localNetworkAccess
        )
            return
        if (expected.withWireGuardEnabled(enabled) == null) return
        viewModelScope.launch {
            if (enabled) {
                permissionGate.request { persistWireGuard(expected, enabled) }
            } else {
                persistWireGuard(expected, enabled)
            }
        }
    }

    private suspend fun persistWireGuard(expected: LocalNetworkAccess, enabled: Boolean) {
        if (!wireGuardSaving.compareAndSet(expect = false, update = true)) return
        val replacement = expected.withWireGuardEnabled(enabled)
        val saved =
            try {
                replacement != null && saveWireGuard(expected, replacement)
            } finally {
                wireGuardSaving.value = false
            }
        // Asking follows the save, so the switch takes effect whatever the user answers.
        if (saved && replacement != null && turnsOnWifiNames(expected, replacement)) {
            _uiSideEffect.send(UiSideEffect.RequestWifiNames)
        }
    }

    private suspend fun saveWireGuard(
        expected: LocalNetworkAccess,
        replacement: LocalNetworkAccess,
    ): Boolean {
        val saved =
            expected == settingsRepository.settingsUpdates.value?.localNetworkAccess &&
                settingsRepository.setLocalNetworkAccess(replacement, expected).isRight()
        if (!saved) _uiSideEffect.send(UiSideEffect.ConnectError.Generic)
        return saved
    }

    fun onReconnectClick() {
        viewModelScope.launch {
            connectionProxy.reconnect().onLeft {
                _uiSideEffect.send(UiSideEffect.ConnectError.Generic)
            }
        }
    }

    fun onConnectClick() {
        viewModelScope.launch { permissionGate.request(::connectMullvad) }
    }

    private suspend fun connectMullvad() {
        connectionProxy.connect().onLeft {
            // This includes preparation changing after the gate. Never launch an activity
            // with no pending continuation or retry the connection recursively.
            _uiSideEffect.send(UiSideEffect.ConnectError.Generic)
        }
    }

    fun createVpnProfileResult(hasVpnPermission: Boolean) {
        viewModelScope.launch { permissionGate.complete(hasVpnPermission) }
    }

    internal fun markVpnPermissionLaunched(request: PrepareError.NotPrepared): Boolean =
        permissionGate.markLaunched(request)

    fun vpnPermissionLaunchFailed() {
        permissionGate.launchFailed()
    }

    fun onCancelClick() {
        permissionGate.cancel()
        viewModelScope.launch {
            connectionProxy.disconnect(DisconnectReason.USER_INITIATED_CANCEL_BUTTON).onLeft {
                _uiSideEffect.send(UiSideEffect.ConnectError.Generic)
            }
        }
    }

    fun onManageAccountClick() {
        viewModelScope.launch {
            val wwwAuthToken = accountRepository.getWebsiteAuthToken()
            _uiSideEffect.send(UiSideEffect.OpenAccountManagementPageInBrowser(wwwAuthToken))
        }
    }

    fun openAppListing() = viewModelScope.launch {
        val target = resolveAppListing()
        val sideEffect =
            UiSideEffect.OpenUri(
                uri = target.listingUri.toUri(),
                errorMessage = target.errorMessage,
            )
        _uiSideEffect.send(sideEffect)
    }

    fun dismissNewDeviceNotification() {
        newDeviceRepository.clearNewDeviceCreatedNotification()
    }

    fun dismissAndroid16UpgradeWarning() = viewModelScope.launch {
        userPreferencesRepository.setShowAndroid16ConnectWarning(false)
    }

    fun dismissNewChangelogNotification() = viewModelScope.launch {
        changelogRepository.setDismissNewChangelogNotification()
    }

    fun dismissMultihopMigrationWarning() = viewModelScope.launch {
        userPreferencesRepository.setHasDismissedMultihopMigrationGuideBanner()
    }

    fun setHasShownNotificationPrompt() = viewModelScope.launch {
        hasShownNotificationPromptRepository.setHasShowNotificationPrompt(true)
    }

    private fun outOfTimeEffect() =
        outOfTimeUseCase.isOutOfTime.filter { it == true }.map { UiSideEffect.OutOfTime }

    private fun revokedDeviceEffect() =
        deviceRepository.deviceState.filterIsInstance<DeviceState.Revoked>().map {
            UiSideEffect.RevokedDevice
        }

    private fun showNotificationPromptEffect() =
        hasShownNotificationPromptRepository.hasShowNotificationPrompt
            .filter { !it }
            .map { UiSideEffect.ShowNotificationPermissionPrompt }

    sealed interface UiSideEffect {
        data class OpenAccountManagementPageInBrowser(val token: WebsiteAuthToken?) : UiSideEffect

        data object OutOfTime : UiSideEffect

        data class OpenUri(val uri: Uri, val errorMessage: String) : UiSideEffect

        data object RevokedDevice : UiSideEffect

        data class NotPrepared(val prepareError: PrepareError) : UiSideEffect

        sealed interface ConnectError : UiSideEffect {
            data object Generic : ConnectError

            data class PermissionDenied(val systemVpnSettingsAvailable: Boolean) : ConnectError
        }

        data object ShowNotificationPermissionPrompt : UiSideEffect

        data object RequestWifiNames : UiSideEffect
    }
}
