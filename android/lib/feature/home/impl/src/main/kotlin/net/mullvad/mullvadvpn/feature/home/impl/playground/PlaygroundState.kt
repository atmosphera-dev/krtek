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
    fun link(tunnel: PreviewTunnel): PreviewLink =
        when (tunnel) {
            PreviewTunnel.Mullvad -> mullvad
            PreviewTunnel.WireGuard -> wireGuard
        }

    fun withLink(tunnel: PreviewTunnel, link: PreviewLink): PreviewConnections =
        when (tunnel) {
            PreviewTunnel.Mullvad -> copy(mullvad = link)
            PreviewTunnel.WireGuard -> copy(wireGuard = link)
        }

    fun showsConnectingBanner(lockdown: Boolean): Boolean =
        lockdown && (mullvad == PreviewLink.Connecting || wireGuard == PreviewLink.Connecting)
}

internal enum class PreviewPreset(
    @StringRes val label: Int,
    val tunnel: PreviewTunnel,
    val link: PreviewLink,
) {
    MullvadConnecting(
        R.string.playground_mullvad_connecting,
        PreviewTunnel.Mullvad,
        PreviewLink.Connecting,
    ),
    MullvadConnected(
        R.string.playground_mullvad_connected,
        PreviewTunnel.Mullvad,
        PreviewLink.Connected,
    ),
    MullvadBlocked(R.string.playground_error_blocked, PreviewTunnel.Mullvad, PreviewLink.Blocked),
    WireGuardConnecting(
        R.string.playground_wireguard_connecting,
        PreviewTunnel.WireGuard,
        PreviewLink.Connecting,
    ),
    WireGuardConnected(
        R.string.playground_wireguard_connected,
        PreviewTunnel.WireGuard,
        PreviewLink.Connected,
    ),
    WireGuardError(
        R.string.playground_wireguard_error,
        PreviewTunnel.WireGuard,
        PreviewLink.Blocked,
    ),
}

internal fun isPreviewOptionActive(
    connections: PreviewConnections,
    option: PreviewPreset,
): Boolean = connections.link(option.tunnel) == option.link

internal fun togglePreviewOption(
    connections: PreviewConnections,
    option: PreviewPreset,
): PreviewConnections =
    connections.withLink(
        option.tunnel,
        if (isPreviewOptionActive(connections, option)) PreviewLink.Off else option.link,
    )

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
