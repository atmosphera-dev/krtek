package net.mullvad.mullvadvpn.feature.home.impl.playground

import androidx.annotation.StringRes
import net.mullvad.mullvadvpn.lib.ui.resource.R

internal enum class PreviewLink {
    Off,
    Connecting,
    Connected,
    Blocked,
}

internal enum class PreviewTunnel {
    Mullvad,
    WireGuard,
}

internal data class PreviewConnections(
    val mullvad: PreviewLink = PreviewLink.Off,
    val wireGuard: PreviewLink = PreviewLink.Off,
) {
    fun withLink(tunnel: PreviewTunnel, link: PreviewLink): PreviewConnections =
        when (tunnel) {
            PreviewTunnel.Mullvad -> copy(mullvad = link)
            PreviewTunnel.WireGuard -> copy(wireGuard = link)
        }

    fun showsConnectingBanner(lockdown: Boolean): Boolean =
        lockdown && (mullvad == PreviewLink.Connecting || wireGuard == PreviewLink.Connecting)
}

internal enum class PreviewPreset(@StringRes val label: Int, val connections: PreviewConnections) {
    Disconnected(R.string.disconnected, PreviewConnections()),
    MullvadConnecting(
        R.string.playground_mullvad_connecting,
        PreviewConnections(mullvad = PreviewLink.Connecting),
    ),
    MullvadConnected(
        R.string.playground_mullvad_connected,
        PreviewConnections(mullvad = PreviewLink.Connected),
    ),
    WireGuardConnecting(
        R.string.playground_wireguard_connecting,
        PreviewConnections(wireGuard = PreviewLink.Connecting),
    ),
    WireGuardConnected(
        R.string.playground_wireguard_connected,
        PreviewConnections(wireGuard = PreviewLink.Connected),
    ),
    BothConnected(
        R.string.playground_both_connected,
        PreviewConnections(PreviewLink.Connected, PreviewLink.Connected),
    ),
    Blocked(R.string.playground_error_blocked, PreviewConnections(mullvad = PreviewLink.Blocked)),
    WireGuardError(
        R.string.playground_wireguard_error,
        PreviewConnections(wireGuard = PreviewLink.Blocked),
    ),
}

internal const val MinConnectingSeconds = 0.5f
internal const val MaxConnectingSeconds = 10f
private const val DefaultConnectingSeconds = 3f
private const val MillisPerSecond = 1000L

internal data class PlaygroundState(
    val connections: PreviewConnections = PreviewConnections(),
    val lockdown: Boolean = true,
    val showStars: Boolean = false,
    val reduceMotion: Boolean = false,
    val autoCycle: Boolean = false,
    val connectingSeconds: Float = DefaultConnectingSeconds,
    val animationSpeed: Float = 1f,
)

internal fun connectingMillis(seconds: Float): Long =
    (seconds.coerceIn(MinConnectingSeconds, MaxConnectingSeconds) * MillisPerSecond).toLong()
