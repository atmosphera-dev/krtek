package net.mullvad.mullvadvpn.app.service

import net.mullvad.mullvadvpn.lib.endpoint.ApiEndpointOverride
import net.mullvad.talpid.HomeTunnelVault

object MullvadDaemon {
    init {
        System.loadLibrary("mullvad_jni")
    }

    @Suppress("LongParameterList")
    external fun initialize(
        vpnService: MullvadVpnService,
        rpcSocketPath: String,
        filesDirectory: String,
        cacheDirectory: String,
        apiEndpointOverride: ApiEndpointOverride?,
        extraMetadata: Map<String, String>,
        homeVault: HomeTunnelVault = HomeTunnelVault(vpnService.noBackupFilesDir),
    )

    external fun shutdown()
}
