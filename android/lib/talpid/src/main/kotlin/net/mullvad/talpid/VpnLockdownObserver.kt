package net.mullvad.talpid

import android.content.ContentResolver
import android.database.ContentObserver
import android.net.VpnService
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import co.touchlab.kermit.Logger

/** Owns OS configuration observation, independently of physical-network eligibility. */
internal class VpnLockdownObserver(
    private val resolver: ContentResolver,
    handler: Handler,
    private val read: () -> Boolean?,
    private val publish: (Boolean) -> Unit,
    private val publishObserved: (Boolean?) -> Unit = {},
    private val settingsChanged: () -> Unit = {},
) : ContentObserver(handler) {
    private var closed = false
    private var registered = false

    @Synchronized
    fun start() {
        check(!closed)
        if (registered) return
        try {
            resolver.registerContentObserver(
                Settings.Secure.getUriFor("always_on_vpn_lockdown"),
                false,
                this,
            )
            resolver.registerContentObserver(
                Settings.Secure.getUriFor("always_on_vpn_app"),
                false,
                this,
            )
            registered = true
        } catch (_: RuntimeException) {
            Logger.w("VPN lockdown observation unavailable; retaining blocking DNS coverage")
        }
        refresh()
    }

    override fun onChange(selfChange: Boolean) {
        refresh()
        settingsChanged()
    }

    /** Settings and successful capture establishment both change the usable OS view. */
    @Synchronized
    fun refresh() {
        if (closed) return
        val observed = if (registered) runCatching(read).getOrNull() else null
        publish(observed ?: true)
        publishObserved(observed)
    }

    @Synchronized
    fun close() {
        closed = true
        resolver.unregisterContentObserver(this)
        publishObserved(null)
    }
}

internal fun startVpnLockdownObserver(
    service: VpnService,
    registration: Long,
    publishObserved: (Boolean?) -> Unit,
): VpnLockdownObserver =
    VpnLockdownObserver(
            service.contentResolver,
            Handler(Looper.getMainLooper()),
            { service.readVpnLockdownSetting() },
            { locked ->
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    LocalCaptureNetworkBridge.lockdownChanged(registration, locked)
                }
            },
            publishObserved,
            { LocalCaptureNetworkBridge.setUpChanged(registration, explained = true) },
        )
        .also { it.start() }

private fun VpnService.readVpnLockdownSetting(): Boolean? =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        isLockdownEnabled
    } else {
        // Android 9 stores app Always-on settings here, but has no public VpnService getter.
        val owner = Settings.Secure.getString(contentResolver, "always_on_vpn_app")
        val value = Settings.Secure.getInt(contentResolver, "always_on_vpn_lockdown", 0)
        if (owner == packageName) value != 0 else if (value == 0) false else null
    }

// The public getter is scoped to this VPN service. A false from it alone cannot
// authorize physical traffic before establishment or under another VPN owner.
internal fun VpnService.weatherLockdown(): Int =
    try {
        val setting = Settings.Secure.getString(contentResolver, "always_on_vpn_lockdown")
        val serviceLockdown = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && isLockdownEnabled
        when {
            serviceLockdown || setting == "1" -> 1
            setting == null || setting == "0" -> 0
            else -> -1
        }
    } catch (_: RuntimeException) {
        -1
    }
