package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.viewModelScope
import app.cash.turbine.test
import arrow.core.left
import arrow.core.right
import io.mockk.Runs
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.every
import io.mockk.just
import io.mockk.mockk
import io.mockk.unmockkAll
import io.mockk.verify
import java.util.UUID
import kotlin.collections.emptyList
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.feature.home.impl.connect.notificationbanner.InAppNotificationController
import net.mullvad.mullvadvpn.lib.common.test.TestCoroutineRule
import net.mullvad.mullvadvpn.lib.model.AccountData
import net.mullvad.mullvadvpn.lib.model.ConnectError
import net.mullvad.mullvadvpn.lib.model.ConnectionPath
import net.mullvad.mullvadvpn.lib.model.DeviceState
import net.mullvad.mullvadvpn.lib.model.DisconnectReason
import net.mullvad.mullvadvpn.lib.model.ErrorState
import net.mullvad.mullvadvpn.lib.model.GeoIpLocation
import net.mullvad.mullvadvpn.lib.model.GroupNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionGroup
import net.mullvad.mullvadvpn.lib.model.HomeConditions
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.InAppNotification
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.PrepareError
import net.mullvad.mullvadvpn.lib.model.Prepared
import net.mullvad.mullvadvpn.lib.model.SetLocalNetworkAccessError
import net.mullvad.mullvadvpn.lib.model.Settings
import net.mullvad.mullvadvpn.lib.model.SsidIdentity
import net.mullvad.mullvadvpn.lib.model.TunnelEndpoint
import net.mullvad.mullvadvpn.lib.model.TunnelState
import net.mullvad.mullvadvpn.lib.model.WebsiteAuthToken
import net.mullvad.mullvadvpn.lib.repository.AccountRepository
import net.mullvad.mullvadvpn.lib.repository.ChangelogRepository
import net.mullvad.mullvadvpn.lib.repository.ConnectionProxy
import net.mullvad.mullvadvpn.lib.repository.DeviceRepository
import net.mullvad.mullvadvpn.lib.repository.PaymentLogic
import net.mullvad.mullvadvpn.lib.repository.RelayListRepository
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository
import net.mullvad.mullvadvpn.lib.repository.UserPreferencesRepository
import net.mullvad.mullvadvpn.lib.usecase.ConnectionPathUseCase
import net.mullvad.mullvadvpn.lib.usecase.LastKnownLocationUseCase
import net.mullvad.mullvadvpn.lib.usecase.MultihopGuideMigrationHintUseCase
import net.mullvad.mullvadvpn.lib.usecase.OutOfTimeUseCase
import net.mullvad.mullvadvpn.lib.usecase.SelectedLocationTitleUseCase
import net.mullvad.mullvadvpn.lib.usecase.SystemVpnSettingsAvailableUseCase
import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.ExtendWith

@ExtendWith(TestCoroutineRule::class)
@OptIn(ExperimentalCoroutinesApi::class)
class ConnectViewModelTest {
    private lateinit var viewModel: ConnectViewModel

    private val accountExpiryState = MutableStateFlow<AccountData?>(null)
    private val device = MutableStateFlow<DeviceState?>(null)
    private val notifications = MutableStateFlow<List<InAppNotification>>(emptyList())
    private val settings = MutableStateFlow<Settings?>(null)
    private val home =
        HomeTunnel(
            id = UUID.randomUUID(),
            enabled = false,
            routedPrefixes = listOf("10.0.0.0/24"),
            peer =
                HomeTunnel.Peer(
                    listOf("10.0.0.0/24"),
                    "home.example",
                    51820,
                    List(32) { 1.toByte() },
                    25,
                ),
            network = HomeTunnel.Network(listOf("10.0.0.2/24"), 1280, emptyList()),
            secretRef = UUID.randomUUID(),
        )
    private val policy = LocalNetworkAccess(homeTunnels = listOf(home))
    private val consent = PrepareError.NotPrepared(mockk())

    private fun consentPrompt(effect: ConnectViewModel.UiSideEffect): PrepareError.NotPrepared =
        assertIs<PrepareError.NotPrepared>(
            assertIs<ConnectViewModel.UiSideEffect.NotPrepared>(effect).prepareError
        )

    private fun markConsentLaunched(effect: ConnectViewModel.UiSideEffect) {
        assertTrue(viewModel.markVpnPermissionLaunched(consentPrompt(effect)))
    }

    // Service connections
    private val mockConnectionProxy: ConnectionProxy = mockk()
    private val mockLocation: GeoIpLocation = mockk(relaxed = true)

    // Account Repository
    private val mockAccountRepository: AccountRepository = mockk(relaxed = true)

    // Device Repository
    private val mockDeviceRepository: DeviceRepository = mockk()

    // Changelog Repository
    private val mockChangelogRepository: ChangelogRepository = mockk()

    // In App Notifications
    private val mockInAppNotificationController: InAppNotificationController = mockk()

    // Select location use case
    private val mockSelectedLocationTitleUseCase: SelectedLocationTitleUseCase = mockk()

    // Payment use case
    private val mockPaymentUseCase: PaymentLogic = mockk(relaxed = true)

    // Flows
    private val tunnelState = MutableStateFlow<TunnelState>(TunnelState.Disconnected())
    private val selectedRelayItemFlow = MutableStateFlow<String?>(null)
    private val lastKnownLocationFlow = MutableStateFlow<GeoIpLocation?>(null)

    // Out Of Time Use Case
    private val outOfTimeUseCase: OutOfTimeUseCase = mockk()
    private val outOfTimeViewFlow = MutableStateFlow(false)

    // Last known location
    private val mockLastKnownLocationUseCase: LastKnownLocationUseCase = mockk()

    // System VPN Settings
    private val mockSystemVpnSettingsUseCase: SystemVpnSettingsAvailableUseCase = mockk()

    private val mockRelayListRepository: RelayListRepository = mockk()
    private val mockConnectionPathUseCase: ConnectionPathUseCase = mockk()

    private val mockUserPreferencesRepository: UserPreferencesRepository = mockk()
    private val mockSettingsRepository: SettingsRepository = mockk()

    private val mockMultihopGuideMigrationHintUseCase: MultihopGuideMigrationHintUseCase = mockk()

    @BeforeEach
    fun setup() {
        every { mockAccountRepository.accountData } returns accountExpiryState

        every { mockDeviceRepository.deviceState } returns device

        coEvery { mockDeviceRepository.updateDevice() } just Runs

        every { mockInAppNotificationController.notifications } returns notifications

        every { mockConnectionProxy.tunnelState } returns tunnelState
        every { mockConnectionProxy.prepare() } returns Prepared.right()

        every { mockLastKnownLocationUseCase.lastKnownDisconnectedLocation } returns
            lastKnownLocationFlow

        every { mockConnectionPathUseCase() } returns flowOf(ConnectionPath())
        every { mockRelayListRepository.relayList } returns MutableStateFlow(listOf())

        every { mockLocation.country } returns "dummy country"

        every { mockSelectedLocationTitleUseCase() } returns selectedRelayItemFlow

        every { outOfTimeUseCase.isOutOfTime } returns outOfTimeViewFlow

        every { mockMultihopGuideMigrationHintUseCase() } returns flowOf(false)
        every { mockSettingsRepository.settingsUpdates } returns settings
        every { mockSettingsRepository.homeTunnelStatus } returns MutableStateFlow(null)
        every { mockSettingsRepository.vpnLockdown } returns MutableStateFlow(null)
        every { mockSettingsRepository.localNetworkStatus } returns MutableStateFlow(null)
        viewModel =
            ConnectViewModel(
                accountRepository = mockAccountRepository,
                deviceRepository = mockDeviceRepository,
                changelogRepository = mockChangelogRepository,
                inAppNotificationController = mockInAppNotificationController,
                newDeviceRepository = mockk(),
                userPreferencesRepository = mockUserPreferencesRepository,
                outOfTimeUseCase = outOfTimeUseCase,
                paymentUseCase = mockPaymentUseCase,
                selectedLocationTitleUseCase = mockSelectedLocationTitleUseCase,
                connectionProxy = mockConnectionProxy,
                lastKnownLocationUseCase = mockLastKnownLocationUseCase,
                systemVpnSettingsUseCase = mockSystemVpnSettingsUseCase,
                isPlayBuild = false,
                resolveAppListing = mockk(),
                relayListRepository = mockRelayListRepository,
                connectionPath = mockConnectionPathUseCase,
                multihopGuideMigrationHintUseCase = mockMultihopGuideMigrationHintUseCase,
                hasShownNotificationPromptRepository = mockk(relaxed = true),
                settingsRepository = mockSettingsRepository,
            )
    }

    @AfterEach
    fun teardown() {
        viewModel.viewModelScope.coroutineContext.cancel()
        unmockkAll()
    }

    @Test
    fun `uiState should emit initial state by default`() = runTest {
        viewModel.uiState.test { assertEquals(ConnectUiState.INITIAL, awaitItem()) }
    }

    @Test
    fun `given change in tunnel state uiState should emit new tunnel state`() = runTest {
        val tunnelStateTestItem = TunnelState.Connected(mockk(relaxed = true), null, emptyList())

        viewModel.uiState.test {
            assertEquals(ConnectUiState.INITIAL, awaitItem())
            tunnelState.emit(tunnelStateTestItem)
            val result = awaitItem()
            assertEquals(tunnelStateTestItem, result.tunnelState)
        }
    }

    @Test
    fun `given change in tunnelState uiState should emit new tunnelState`() = runTest {
        // Arrange
        val tunnelEndpoint: TunnelEndpoint = mockk()
        val location: GeoIpLocation = mockk()
        val tunnelStateTestItem = TunnelState.Connected(tunnelEndpoint, location, emptyList())
        every { location.ipv4?.hostAddress } returns "1.1.1.1"
        every { location.hostname } returns "hostname"

        // Act, Assert
        viewModel.uiState.test {
            assertEquals(ConnectUiState.INITIAL, awaitItem())
            tunnelState.emit(tunnelStateTestItem)
            val result = awaitItem()
            assertEquals(tunnelStateTestItem, result.tunnelState)
        }
    }

    @Test
    fun `given RelayListUseCase returns new selectedRelayItem uiState should emit new selectedRelayItem`() =
        runTest {
            val selectedRelayItemTitle = "Item"
            viewModel.uiState.test {
                assertEquals(ConnectUiState.INITIAL, awaitItem())

                selectedRelayItemFlow.value = selectedRelayItemTitle
                assertEquals(selectedRelayItemTitle, awaitItem().selectedRelayItemTitle)
            }
        }

    @Test
    fun `given new location in tunnel state uiState should emit new location`() = runTest {
        val locationTestItem =
            GeoIpLocation(
                ipv4 = mockk(relaxed = true),
                ipv6 = mockk(relaxed = true),
                country = "Sweden",
                city = "Gothenburg",
                hostname = "Host",
                entryHostname = "EntryHost",
                latitude = 57.7065,
                longitude = 11.967,
                entryCountry = "Sweden",
                entryCity = "Gothenburg",
            )

        // Act, Assert
        viewModel.uiState.test {
            tunnelState.emit(TunnelState.Disconnected(null))

            // Start of with no location
            assertNull(awaitItem().internetLocation)

            // After updated we show latest
            tunnelState.emit(TunnelState.Disconnected(locationTestItem))
            assertEquals(locationTestItem, awaitItem().internetLocation)
        }
    }

    @Test
    fun `initial state should not include any location`() =
        // Arrange
        runTest {
            val locationTestItem = null

            // Act, Assert
            viewModel.uiState.test { assertEquals(locationTestItem, awaitItem().internetLocation) }
        }

    @Test
    fun `onDisconnectClick should invoke disconnect on ConnectionProxy`() = runTest {
        // Arrange
        val mockDisconnectReason = DisconnectReason.USER_INITIATED_DISCONNECT_BUTTON
        coEvery { mockConnectionProxy.disconnect(any()) } returns true.right()

        // Act
        viewModel.onDisconnectClick()

        // Assert
        coVerify { mockConnectionProxy.disconnect(mockDisconnectReason) }
    }

    @Test
    fun `onReconnectClick should invoke reconnect on ConnectionProxy`() = runTest {
        // Arrange
        coEvery { mockConnectionProxy.reconnect() } returns true.right()

        // Act
        viewModel.onReconnectClick()

        // Assert
        coVerify { mockConnectionProxy.reconnect() }
    }

    @Test
    fun `onConnectClick should invoke connect on ConnectionProxy`() = runTest {
        // Arrange
        coEvery { mockConnectionProxy.connect() } returns true.right()

        // Act
        viewModel.onConnectClick()

        // Assert
        coVerify { mockConnectionProxy.connect() }
    }

    @Test
    fun `onCancelClick should invoke disconnect on ConnectionProxy`() = runTest {
        // Arrange
        val mockDisconnectReason = DisconnectReason.USER_INITIATED_CANCEL_BUTTON
        coEvery { mockConnectionProxy.disconnect(any()) } returns true.right()

        // Act
        viewModel.onCancelClick()

        // Assert
        coVerify { mockConnectionProxy.disconnect(mockDisconnectReason) }
    }

    @Test
    fun `given InAppNotificationController returns TunnelStateError notification uiState should emit notification`() =
        runTest {
            // Arrange
            val mockErrorState: ErrorState = mockk()
            every { mockErrorState.cause } returns mockk()
            val expectedConnectNotificationState =
                InAppNotification.TunnelStateError(mockErrorState)

            // Act, Assert
            viewModel.uiState.test {
                assertEquals(ConnectUiState.INITIAL, awaitItem())
                notifications.value = listOf(expectedConnectNotificationState)
                assertEquals(expectedConnectNotificationState, awaitItem().inAppNotification)
            }
        }

    @Test
    fun `onShowAccountClick call should result in uiSideEffect emitting OpenAccountManagementPageInBrowser`() =
        runTest {
            // Arrange
            val mockToken = WebsiteAuthToken.fromString("154c4cc94810fddac78398662b7fa0c7")
            coEvery { mockAccountRepository.getWebsiteAuthToken() } returns mockToken

            // Act, Assert
            viewModel.uiSideEffect.test {
                viewModel.onManageAccountClick()
                val action = awaitItem()
                assertIs<ConnectViewModel.UiSideEffect.OpenAccountManagementPageInBrowser>(action)
                assertEquals(mockToken, action.token)
            }
        }

    @Test
    fun `given OutOfTimeUseCase returns true uiSideEffect should emit OutOfTime`() = runTest {
        // Arrange
        val deferred = async { viewModel.uiSideEffect.first() }

        // Act
        viewModel.uiState.test {
            awaitItem()
            outOfTimeViewFlow.value = true
        }

        // Assert
        assertIs<ConnectViewModel.UiSideEffect.OutOfTime>(deferred.await())
    }

    @Test
    fun `given tunnel state error should emit last known disconnected location as location`() =
        runTest {
            // Arrange
            val tunnel = TunnelState.Error(mockk(relaxed = true))
            val lastKnownLocation: GeoIpLocation = mockk(relaxed = true)

            // Act, Assert
            viewModel.uiState.test {
                assertEquals(ConnectUiState.INITIAL, awaitItem())
                lastKnownLocationFlow.emit(lastKnownLocation)
                tunnelState.emit(tunnel)
                awaitItem()
                val result = awaitItem()
                assertEquals(lastKnownLocation, result.internetLocation)
            }
        }

    @Test
    fun `ensure prepared Home enable persists exact policy without Mullvad`() = runTest {
        settings.value = mockk { every { localNetworkAccess } returns policy }
        coEvery { mockSettingsRepository.setLocalNetworkAccess(any(), any()) } returns Unit.right()
        viewModel.onWireGuardChanged(policy, true)
        runCurrent()
        coVerify(exactly = 1) {
            mockSettingsRepository.setLocalNetworkAccess(
                policy.withWireGuardEnabled(true)!!,
                policy,
            )
        }
        coVerify(exactly = 0) { mockConnectionProxy.connect() }
    }

    @Test
    fun `should ask for wifi names once a tunnel that compares them is saved as on`() = runTest {
        val conditional = conditionalPolicy(ssids = listOf("Home"))
        settings.value = mockk { every { localNetworkAccess } returns conditional }
        coEvery { mockSettingsRepository.setLocalNetworkAccess(any(), any()) } returnsMany
            listOf(SetLocalNetworkAccessError.Conflict.left(), Unit.right())
        viewModel.uiSideEffect.test {
            viewModel.onWireGuardChanged(conditional, true)
            assertEquals(ConnectViewModel.UiSideEffect.ConnectError.Generic, awaitItem())
            runCurrent()
            expectNoEvents()
            viewModel.onWireGuardChanged(conditional, true)
            assertEquals(ConnectViewModel.UiSideEffect.RequestWifiNames, awaitItem())
            coVerify(exactly = 2) {
                mockSettingsRepository.setLocalNetworkAccess(
                    conditional.withWireGuardEnabled(true)!!,
                    conditional,
                )
            }
        }
    }

    @Test
    fun `should not ask for wifi names when none are compared or the tunnel is turned off`() =
        runTest {
            val names = conditionalPolicy(ssids = listOf("Home"))
            coEvery { mockSettingsRepository.setLocalNetworkAccess(any(), any()) } returns
                Unit.right()
            viewModel.uiSideEffect.test {
                for ((current, enable) in
                    listOf(
                        policy to true,
                        conditionalPolicy(cidrs = listOf("10.4.0.0/16")) to true,
                        names.withWireGuardEnabled(true)!! to false,
                    )) {
                    settings.value = mockk { every { localNetworkAccess } returns current }
                    viewModel.onWireGuardChanged(current, enable)
                    runCurrent()
                    coVerify(exactly = 1) {
                        mockSettingsRepository.setLocalNetworkAccess(
                            current.withWireGuardEnabled(enable)!!,
                            current,
                        )
                    }
                    expectNoEvents()
                }
            }
        }

    private fun conditionalPolicy(
        ssids: List<String> = emptyList(),
        cidrs: List<String> = emptyList(),
    ) =
        policy.copy(
            homeTunnels =
                listOf(
                    home.copy(
                        conditions =
                            HomeConditions(
                                enabled = true,
                                groups =
                                    ssids.map {
                                        val ssid = checkNotNull(SsidIdentity.fromUserText(it))
                                        HomeConditionGroup(GroupNetwork.Wifi(ssid))
                                    } + cidrs.map { HomeConditionGroup(GroupNetwork.Any, it) },
                            )
                    )
                )
        )

    @Test
    fun `ensure Home grant resumes only original action and duplicate result is ignored`() =
        runTest {
            settings.value = mockk { every { localNetworkAccess } returns policy }
            coEvery { mockSettingsRepository.setLocalNetworkAccess(any(), any()) } returns
                Unit.right()
            every { mockConnectionProxy.prepare() } returns consent.left()
            viewModel.uiSideEffect.test {
                viewModel.onWireGuardChanged(policy, true)
                markConsentLaunched(awaitItem())
                viewModel.onConnectClick()
                runCurrent()
                coVerify(exactly = 0) { mockSettingsRepository.setLocalNetworkAccess(any(), any()) }
                every { mockConnectionProxy.prepare() } returns Prepared.right()
                viewModel.createVpnProfileResult(true)
                runCurrent()
                viewModel.createVpnProfileResult(true)
                runCurrent()
                coVerify(exactly = 1) {
                    mockSettingsRepository.setLocalNetworkAccess(
                        policy.withWireGuardEnabled(true)!!,
                        policy,
                    )
                }
                coVerify(exactly = 0) { mockConnectionProxy.connect() }
            }
        }

    @Test
    fun `ensure Home denial preserves policy and reports permission denial`() = runTest {
        settings.value = mockk { every { localNetworkAccess } returns policy }
        every { mockConnectionProxy.prepare() } returns consent.left()
        every { mockSystemVpnSettingsUseCase() } returns true
        viewModel.uiSideEffect.test {
            viewModel.onWireGuardChanged(policy, true)
            markConsentLaunched(awaitItem())
            viewModel.createVpnProfileResult(false)
            assertEquals(
                ConnectViewModel.UiSideEffect.ConnectError.PermissionDenied(true),
                awaitItem(),
            )
            coVerify(exactly = 0) { mockSettingsRepository.setLocalNetworkAccess(any(), any()) }
            coVerify(exactly = 0) { mockConnectionProxy.connect() }
        }
    }

    @Test
    fun `ensure Home grant rejects policy changed during consent`() = runTest {
        settings.value = mockk { every { localNetworkAccess } returns policy }
        every { mockConnectionProxy.prepare() } returns consent.left()
        viewModel.uiSideEffect.test {
            viewModel.onWireGuardChanged(policy, true)
            markConsentLaunched(awaitItem())
            settings.value = mockk {
                every { localNetworkAccess } returns policy.copy(enabled = true)
            }
            every { mockConnectionProxy.prepare() } returns Prepared.right()
            viewModel.createVpnProfileResult(true)
            assertEquals(ConnectViewModel.UiSideEffect.ConnectError.Generic, awaitItem())
            coVerify(exactly = 0) { mockSettingsRepository.setLocalNetworkAccess(any(), any()) }
            coVerify(exactly = 0) { mockConnectionProxy.connect() }
        }
    }

    @Test
    fun `ensure Home off retires pending enable until old result drains`() = runTest {
        settings.value = mockk { every { localNetworkAccess } returns policy }
        every { mockConnectionProxy.prepare() } returns consent.left()
        viewModel.uiSideEffect.test {
            viewModel.onWireGuardChanged(policy, true)
            markConsentLaunched(awaitItem())
            viewModel.onWireGuardChanged(policy, false)
            viewModel.onConnectClick()
            runCurrent()
            every { mockConnectionProxy.prepare() } returns Prepared.right()
            viewModel.createVpnProfileResult(true)
            runCurrent()
            coVerify(exactly = 0) { mockSettingsRepository.setLocalNetworkAccess(any(), any()) }
            coVerify(exactly = 0) { mockConnectionProxy.connect() }
        }
    }

    @Test
    fun `ensure owner teardown prevents Home continuation`() = runTest {
        settings.value = mockk { every { localNetworkAccess } returns policy }
        every { mockConnectionProxy.prepare() } returns consent.left()
        viewModel.uiSideEffect.test {
            viewModel.onWireGuardChanged(policy, true)
            markConsentLaunched(awaitItem())
            ViewModelStore().apply {
                put("connect", viewModel)
                clear()
            }
            every { mockConnectionProxy.prepare() } returns Prepared.right()
            viewModel.createVpnProfileResult(true)
            runCurrent()
            coVerify(exactly = 0) { mockSettingsRepository.setLocalNetworkAccess(any(), any()) }
            coVerify(exactly = 0) { mockConnectionProxy.connect() }
        }
    }

    @Test
    fun `ensure Mullvad grant connects once and launch failure cannot resume`() = runTest {
        every { mockConnectionProxy.prepare() } returns consent.left()
        coEvery { mockConnectionProxy.connect() } returns true.right()
        viewModel.uiSideEffect.test {
            viewModel.onConnectClick()
            markConsentLaunched(awaitItem())
            viewModel.vpnPermissionLaunchFailed()
            every { mockConnectionProxy.prepare() } returns Prepared.right()
            viewModel.createVpnProfileResult(true)
            runCurrent()
            coVerify(exactly = 0) { mockConnectionProxy.connect() }
            every { mockConnectionProxy.prepare() } returns consent.left()
            viewModel.onConnectClick()
            markConsentLaunched(awaitItem())
            every { mockConnectionProxy.prepare() } returns Prepared.right()
            viewModel.createVpnProfileResult(true)
            runCurrent()
            viewModel.createVpnProfileResult(true)
            runCurrent()
            coVerify(exactly = 1) { mockConnectionProxy.connect() }
        }
    }

    @Test
    fun `ensure disconnect and cancel retire Mullvad consent`() = runTest {
        coEvery { mockConnectionProxy.disconnect(any()) } returns true.right()
        viewModel.uiSideEffect.test {
            for (cancel in listOf(viewModel::onDisconnectClick, viewModel::onCancelClick)) {
                every { mockConnectionProxy.prepare() } returns consent.left()
                viewModel.onConnectClick()
                markConsentLaunched(awaitItem())
                cancel()
                viewModel.onConnectClick()
                runCurrent()
                every { mockConnectionProxy.prepare() } returns Prepared.right()
                viewModel.createVpnProfileResult(true)
                runCurrent()
            }
            coVerify(exactly = 0) { mockConnectionProxy.connect() }
        }
    }

    @Test
    fun `ensure Home disable never prepares and failed save reports generic error`() = runTest {
        val enabled = policy.withWireGuardEnabled(true)!!
        settings.value = mockk { every { localNetworkAccess } returns enabled }
        coEvery { mockSettingsRepository.setLocalNetworkAccess(any(), any()) } returns
            SetLocalNetworkAccessError.Conflict.left()
        viewModel.uiSideEffect.test {
            viewModel.onWireGuardChanged(enabled, false)
            assertEquals(ConnectViewModel.UiSideEffect.ConnectError.Generic, awaitItem())
            coVerify(exactly = 1) { mockSettingsRepository.setLocalNetworkAccess(policy, enabled) }
            verify(exactly = 0) { mockConnectionProxy.prepare() }
            coVerify(exactly = 0) { mockConnectionProxy.connect() }
        }
    }

    @Test
    fun `ensure Connect retries when the consent effect was collected but not launched`() =
        runTest {
            every { mockConnectionProxy.prepare() } returns consent.left()
            coEvery { mockConnectionProxy.connect() } returns true.right()
            lateinit var stale: PrepareError.NotPrepared
            viewModel.uiSideEffect.test {
                viewModel.onConnectClick()
                stale = consentPrompt(awaitItem())
            }
            viewModel.uiSideEffect.test {
                viewModel.onConnectClick()
                val retry = awaitItem()
                assertFalse(viewModel.markVpnPermissionLaunched(stale))
                markConsentLaunched(retry)
                every { mockConnectionProxy.prepare() } returns Prepared.right()
                viewModel.createVpnProfileResult(true)
                runCurrent()
            }
            coVerify(exactly = 1) { mockConnectionProxy.connect() }
        }

    @Test
    fun `ensure Mullvad grant reports resumed connect failure`() = runTest {
        every { mockConnectionProxy.prepare() } returns consent.left()
        coEvery { mockConnectionProxy.connect() } returns
            ConnectError.Unknown(IllegalStateException()).left()
        viewModel.uiSideEffect.test {
            viewModel.onConnectClick()
            markConsentLaunched(awaitItem())
            every { mockConnectionProxy.prepare() } returns Prepared.right()
            viewModel.createVpnProfileResult(true)
            assertEquals(ConnectViewModel.UiSideEffect.ConnectError.Generic, awaitItem())
            coVerify(exactly = 1) { mockConnectionProxy.connect() }
        }
    }

    @Test
    fun `given no vpn system setting available should return the correct permission denied`() =
        runTest {
            // Arrange
            val expectedSideEffect =
                ConnectViewModel.UiSideEffect.ConnectError.PermissionDenied(false)
            every { mockSystemVpnSettingsUseCase.invoke() } returns false

            every { mockConnectionProxy.prepare() } returns consent.left()
            viewModel.uiSideEffect.test {
                viewModel.onConnectClick()
                markConsentLaunched(awaitItem())
                viewModel.createVpnProfileResult(hasVpnPermission = false)
                assertEquals(expectedSideEffect, awaitItem())
            }
        }

    @Test
    fun `given vpn system setting available should return the correct permission denied`() =
        runTest {
            // Arrange
            val expectedSideEffect =
                ConnectViewModel.UiSideEffect.ConnectError.PermissionDenied(true)
            every { mockSystemVpnSettingsUseCase.invoke() } returns true

            every { mockConnectionProxy.prepare() } returns consent.left()
            viewModel.uiSideEffect.test {
                viewModel.onConnectClick()
                markConsentLaunched(awaitItem())
                viewModel.createVpnProfileResult(hasVpnPermission = false)
                assertEquals(expectedSideEffect, awaitItem())
            }
        }
}
