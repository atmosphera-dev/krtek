package net.mullvad.talpid

import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import net.mullvad.mullvadvpn.lib.common.serviceconnection.EmptyServiceConnection

/** One app binding across system VPN rebinds, serialized by the service monitor. */
internal class CaptureServiceLifetime {
    private var binding: ServiceConnection? = null
    var retired: Boolean = false
        private set

    fun retire(service: Context) {
        retired = true
        release(service)
    }

    fun setWanted(service: Context, wanted: Boolean): Boolean =
        when {
            !wanted -> release(service)
            retired -> false
            binding != null -> true
            else -> acquire(service)
        }

    private fun acquire(service: Context): Boolean {
        val candidate = EmptyServiceConnection()
        val accepted =
            service.bindService(
                Intent(service, service.javaClass).setAction(ACTION),
                candidate,
                Context.BIND_AUTO_CREATE or Context.BIND_WAIVE_PRIORITY,
            )
        if (accepted) binding = candidate else service.unbindService(candidate)
        return accepted
    }

    private fun release(service: Context): Boolean {
        binding?.let(service::unbindService)
        binding = null
        return true
    }

    companion object {
        private const val ACTION = "net.mullvad.talpid.CAPTURE_LIFETIME"

        fun matches(intent: Intent?): Boolean = intent?.action == ACTION
    }
}
