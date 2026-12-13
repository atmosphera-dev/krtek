package net.mullvad.mullvadvpn.feature.home.impl.playground

import java.net.InetAddress
import java.net.InetSocketAddress
import java.time.Instant
import java.util.UUID
import net.mullvad.mullvadvpn.feature.home.impl.connect.ConnectUiState
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainWireGuardState
import net.mullvad.mullvadvpn.lib.model.Endpoint
import net.mullvad.mullvadvpn.lib.model.ErrorState
import net.mullvad.mullvadvpn.lib.model.ErrorStateCause
import net.mullvad.mullvadvpn.lib.model.GeoIpLocation
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.TransportProtocol
import net.mullvad.mullvadvpn.lib.model.TunnelEndpoint
import net.mullvad.mullvadvpn.lib.model.TunnelState

private const val FakeServer = "playground.example"
private const val FakePort = 51820
private val FakeRanges = listOf("10.4.20.0/24")
private val FakeAddress = InetAddress.getByAddress(byteArrayOf(-64, 0, 2, 1)) // TEST-NET-1
private val FakeLocation =
    GeoIpLocation(FakeAddress, null, "Sweden", "Stockholm", 0.0, 0.0, FakeServer, null, null, null)
private val FakeEndpoint =
    TunnelEndpoint(
        null,
        Endpoint(InetSocketAddress(FakeAddress, FakePort), TransportProtocol.Udp),
        false,
        null,
        false,
    )
private val FakeHomeTunnel =
    HomeTunnel(
        id = UUID(0, 1),
        enabled = false,
        routedPrefixes = FakeRanges,
        peer = HomeTunnel.Peer(FakeRanges, FakeServer, FakePort, emptyList(), null),
        network = HomeTunnel.Network(emptyList(), null, emptyList()),
        secretRef = UUID(0, 2),
    )

internal fun PlaygroundState.previewConnectState(): ConnectUiState =
    ConnectUiState.INITIAL.copy(
        selectedRelayItemTitle = "Sweden, Stockholm",
        tunnelState = previewMullvad(connections.mullvad),
        internetLocation = FakeLocation.takeIf { connections.mullvad != PreviewLink.Off },
        wireGuard = previewWireGuard(connections.wireGuard, lockdown),
    )

private fun previewMullvad(link: PreviewLink): TunnelState =
    when (link) {
        PreviewLink.Off -> TunnelState.Disconnected()
        PreviewLink.Connecting -> TunnelState.Connecting(FakeEndpoint, FakeLocation, emptyList())
        PreviewLink.Connected -> TunnelState.Connected(FakeEndpoint, FakeLocation, emptyList())
        PreviewLink.Blocked -> TunnelState.Error(ErrorState(ErrorStateCause.StartTunnelError, true))
    }

private fun previewWireGuard(link: PreviewLink, lockdown: Boolean): MainWireGuardState =
    MainWireGuardState(
        policy =
            LocalNetworkAccess(
                homeTunnels = listOf(FakeHomeTunnel.copy(enabled = link != PreviewLink.Off))
            ),
        carrier =
            when (link) {
                PreviewLink.Off -> HomeTunnelState.Inactive
                PreviewLink.Connecting -> HomeTunnelState.Connecting
                PreviewLink.Connected -> HomeTunnelState.Connected(Instant.EPOCH)
                PreviewLink.Blocked -> HomeTunnelState.CarrierFailed
            },
        lockdown = lockdown,
    )
