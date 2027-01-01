package net.mullvad.mullvadvpn.lib.grpc

import arrow.core.Either
import io.mockk.coEvery
import io.mockk.every
import io.mockk.mockk
import io.mockk.spyk
import java.io.File
import java.io.IOException
import java.time.Instant
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import mullvad_daemon.management_interface.ConnectedWifi
import mullvad_daemon.management_interface.DaemonEvent
import mullvad_daemon.management_interface.HomeConditionGroup
import mullvad_daemon.management_interface.HomeConditionNetwork
import mullvad_daemon.management_interface.HomeConditionPause
import mullvad_daemon.management_interface.HomeTunnelStatus
import mullvad_daemon.management_interface.LocalNetworkStatus
import mullvad_daemon.management_interface.ManagementServiceClient
import net.mullvad.mullvadvpn.lib.grpc.mapper.toDomainOrNull
import net.mullvad.mullvadvpn.lib.model.ApiAccessMethodSetting
import net.mullvad.mullvadvpn.lib.model.AppVersionInfo
import net.mullvad.mullvadvpn.lib.model.DeviceState
import net.mullvad.mullvadvpn.lib.model.GroupNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionGroup as ModelGroup
import net.mullvad.mullvadvpn.lib.model.HomeConditionTransport
import net.mullvad.mullvadvpn.lib.model.HomePauseReason
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.RelayList
import net.mullvad.mullvadvpn.lib.model.Settings
import net.mullvad.mullvadvpn.lib.model.SsidIdentity
import net.mullvad.mullvadvpn.lib.model.TunnelState
import org.junit.jupiter.api.Test

@OptIn(ExperimentalCoroutinesApi::class)
class HomeTunnelStatusTest {
    private val rpc = mockk<ManagementServiceClient>(relaxed = true)
    private val events = Channel<DaemonEvent>(Channel.UNLIMITED)
    private val tunnel = mockk<TunnelState>()

    private fun TestScope.service(): ManagementService {
        val service =
            spyk(
                ManagementService(
                    File("unused-home-status-test.sock"),
                    false,
                    backgroundScope,
                    StandardTestDispatcher(testScheduler),
                ),
                recordPrivateCalls = true,
            )
        every { service getProperty "grpc" } returns rpc
        coEvery { rpc.EventsListen().executeIn(any(), Unit) } returns events
        coEvery { service["getTunnelState"]() } returns tunnel
        coEvery { service["getDeviceState"]() } returns mockk<DeviceState>()
        coEvery { service["getSettings"]() } returns mockk<Settings>()
        coEvery { service["getVersionInfo"]() } returns Either.Right(mockk<AppVersionInfo>())
        coEvery { service["getRelayList"]() } returns mockk<RelayList>()
        coEvery { service["getCurrentApiAccessMethod"]() } returns mockk<ApiAccessMethodSetting>()
        return service
    }

    private fun home(revision: Long, state: HomeTunnelStatus.State?) =
        DaemonEvent(event = DaemonEvent.Event.HomeTunnelStatus(HomeTunnelStatus(revision, state)))

    private fun local(revision: Long) =
        LocalNetworkStatus(
            revision = revision,
            observer_available = true,
            current_wifi =
                ConnectedWifi(
                    identity = ConnectedWifi.Identity.Unknown(ConnectedWifi.UnknownReason.PENDING)
                ),
        )

    @Test
    fun `should decode the pause reason and the live assigned address`() {
        val state =
            HomeTunnelStatus.State.PausedByCondition(
                HomeConditionPause(HomeConditionPause.Reason.MatchingCidr("10.4.200.0/26"))
            )
        val underlay =
            HomeConditionNetwork(
                transport = HomeConditionNetwork.Transport.WIFI,
                ssid_hex = "486f6d6557694669",
                addresses = listOf("10.4.200.42/26"),
            )
        val observed = HomeTunnelStatus(1, state, underlay).toDomainOrNull()
        assertEquals(
            HomeTunnelState.PausedByCondition(
                HomePauseReason.MatchingGroup(ModelGroup(GroupNetwork.Any, "10.4.200.0/26"))
            ),
            observed?.state,
        )
        assertEquals(HomeConditionTransport.Wifi, observed?.network?.transport)
        assertEquals("HomeWiFi", observed?.network?.ssid?.displayText())
        assertEquals(listOf("10.4.200.42/26"), observed?.network?.addresses)
        assertNull(HomeTunnelStatus(1, state, underlay.copy(ssid_hex = "xyz")).toDomainOrNull())
    }

    private fun pausedBy(reason: HomeConditionPause.Reason) =
        (HomeTunnelStatus(
                    1,
                    HomeTunnelStatus.State.PausedByCondition(HomeConditionPause(reason)),
                )
                .toDomainOrNull()
                ?.state as? HomeTunnelState.PausedByCondition)
            ?.reason

    @Test
    fun `should read the three ways to name a group the same way`() {
        val name = "486f6d6557694669"
        val range = "10.4.0.0/16"
        val wifi = GroupNetwork.Wifi(checkNotNull(SsidIdentity.fromUserText("HomeWiFi")))
        fun group(group: HomeConditionGroup) =
            pausedBy(HomeConditionPause.Reason.MatchingGroup(group))
        fun named(network: GroupNetwork, cidr: String? = null) =
            HomePauseReason.MatchingGroup(ModelGroup(network, cidr))

        assertEquals(named(wifi), pausedBy(HomeConditionPause.Reason.MatchingSsidHex(name)))
        assertEquals(
            named(GroupNetwork.Any, range),
            pausedBy(HomeConditionPause.Reason.MatchingCidr(range)),
        )
        assertEquals(
            named(wifi, range),
            group(HomeConditionGroup(HomeConditionGroup.Network.WIFI, name, range)),
        )
        assertEquals(
            named(GroupNetwork.AnyWifi),
            group(HomeConditionGroup(HomeConditionGroup.Network.ANY_WIFI)),
        )
        assertEquals(
            named(GroupNetwork.Ethernet, range),
            group(HomeConditionGroup(HomeConditionGroup.Network.ETHERNET, cidr = range)),
        )
    }

    @Test
    fun `should ignore a status with a damaged group`() {
        val ethernet = HomeConditionGroup.Network.ETHERNET
        for (reason in
            listOf(
                HomeConditionPause.Reason.MatchingSsidHex("home"),
                HomeConditionPause.Reason.MatchingCidr("10.4.0.7/16"),
                HomeConditionPause.Reason.MatchingGroup(
                    HomeConditionGroup(ethernet, cidr = "home")
                ),
                HomeConditionPause.Reason.MatchingGroup(HomeConditionGroup(ethernet, "486f6d65")),
            )) assertNull(pausedBy(reason))
    }

    @Test
    fun `should validate before spending a revision and ignore conflicting samples`() = runTest {
        coEvery { rpc.GetHomeTunnelStatus().execute(Unit) } returns
            HomeTunnelStatus(2, HomeTunnelStatus.State.LastHandshakeUnixSeconds(123))
        val service = service()
        service.start()
        runCurrent()
        assertEquals(
            HomeTunnelState.Connected(Instant.ofEpochSecond(123)),
            service.homeTunnelStatus.value?.state,
        )
        assertEquals(
            "Event(type=home-tunnel-status)",
            home(2, HomeTunnelStatus.State.LastHandshakeUnixSeconds(123)).safeEventLogSummary(),
        )

        events.send(home(-1, null))
        events.send(home(-1, HomeTunnelStatus.State.Error(HomeTunnelStatus.Error.UNSPECIFIED)))
        events.send(home(-1, HomeTunnelStatus.State.LastHandshakeUnixSeconds(Long.MAX_VALUE)))
        events.send(home(0, HomeTunnelStatus.State.Error(HomeTunnelStatus.Error.CARRIER_FAILED)))
        events.send(home(2, HomeTunnelStatus.State.Error(HomeTunnelStatus.Error.CARRIER_FAILED)))
        runCurrent()
        assertEquals(
            HomeTunnelState.Connected(Instant.ofEpochSecond(123)),
            service.homeTunnelStatus.value?.state,
        )

        events.send(
            home(3, HomeTunnelStatus.State.Error(HomeTunnelStatus.Error.CREDENTIALS_UNAVAILABLE))
        )
        runCurrent()
        assertEquals(3uL, service.homeTunnelStatus.value?.revision)
        assertEquals(HomeTunnelState.CredentialsUnavailable, service.homeTunnelStatus.value?.state)
        events.send(
            home(4, HomeTunnelStatus.State.Error(HomeTunnelStatus.Error.WAITING_FOR_MULLVAD))
        )
        runCurrent()
        assertEquals(4uL, service.homeTunnelStatus.value?.revision)
        assertEquals(HomeTunnelState.WaitingForMullvad, service.homeTunnelStatus.value?.state)
        service.stop()
    }

    @Test
    fun `should keep a newer unsigned event over a delayed reply and stale event`() = runTest {
        val initial = CompletableDeferred<HomeTunnelStatus>()
        coEvery { rpc.GetHomeTunnelStatus().execute(Unit) } coAnswers { initial.await() }
        val service = service()
        service.start()
        runCurrent()
        events.send(home(Long.MIN_VALUE, HomeTunnelStatus.State.LastHandshakeUnixSeconds(123)))
        events.send(home(Long.MAX_VALUE, HomeTunnelStatus.State.LastHandshakeUnixSeconds(999)))
        initial.complete(HomeTunnelStatus(10, HomeTunnelStatus.State.LastHandshakeUnixSeconds(999)))
        runCurrent()
        assertEquals(Long.MIN_VALUE.toULong(), service.homeTunnelStatus.value?.revision)
        assertEquals(
            HomeTunnelState.Connected(Instant.ofEpochSecond(123)),
            service.homeTunnelStatus.value?.state,
        )
        service.stop()
    }

    @Test
    fun `should clear Home on reconnect without breaking Mullvad or Local on bootstrap error`() =
        runTest {
            coEvery { rpc.GetHomeTunnelStatus().execute(Unit) } returns
                HomeTunnelStatus(70, HomeTunnelStatus.State.LastHandshakeUnixSeconds(123))
            coEvery { rpc.GetLocalNetworkStatus().execute(Unit) } returns local(3)
            val service = service()
            service.start()
            runCurrent()
            assertEquals(70uL, service.homeTunnelStatus.value?.revision)
            val reconnected = Channel<DaemonEvent>(Channel.UNLIMITED)
            coEvery { rpc.EventsListen().executeIn(any(), Unit) } returns reconnected
            coEvery { rpc.GetHomeTunnelStatus().execute(Unit) } throws IOException("old daemon")
            events.close(IOException("disconnected"))
            runCurrent()
            advanceTimeBy(3_001)
            runCurrent()
            assertNull(service.homeTunnelStatus.value)
            reconnected.send(DaemonEvent(event = DaemonEvent.Event.LocalNetworkStatus(local(4))))
            reconnected.send(home(1, HomeTunnelStatus.State.LastHandshakeUnixSeconds(456)))
            runCurrent()
            assertEquals(tunnel, service.tunnelState.first())
            assertEquals(4uL, service.localNetworkStatus.value?.revision)
            assertEquals(1uL, service.homeTunnelStatus.value?.revision)
            service.stop()
            assertNull(service.homeTunnelStatus.value)
        }
}
