package net.mullvad.mullvadvpn.talpid

import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.HomeTunnelStatus
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.SetLocalNetworkAccessError
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository

/** A row owns policy changes only while the daemon still has its last exact write. */
internal class HomeMatrixPolicyTest(private val repository: SettingsRepository) : AutoCloseable {
    private val original = checkNotNull(repository.settingsUpdates.value?.localNetworkAccess)
    private var owned = original

    val policy: LocalNetworkAccess
        get() = owned

    fun setHomeEnabled(enabled: Boolean) {
        val profile = owned.homeTunnels.single()
        replace(owned.copy(homeTunnels = listOf(profile.copy(enabled = enabled))))
    }

    fun replace(next: LocalNetworkAccess) = runBlocking {
        repository.setLocalNetworkAccess(next, owned).onLeft {
            // Keep raw errors and policy values out of instrumentation output.
            val category =
                when (it) {
                    SetLocalNetworkAccessError.Conflict -> "conflict"
                    SetLocalNetworkAccessError.Invalid -> "invalid"
                    is SetLocalNetworkAccessError.Unknown -> "unknown"
                }
            error("Home row policy write rejected: $category")
        }
        // Record what the write returned before waiting for asynchronous readback, so close
        // still has the right CAS operand if this observation times out.
        owned = next
        withTimeout(10_000) { repository.settingsUpdates.first { it?.localNetworkAccess == next } }
        Unit
    }

    fun awaitHomeStatus(predicate: (HomeTunnelStatus) -> Boolean): HomeTunnelStatus = runBlocking {
        withTimeout(30_000) { repository.homeTunnelStatus.filterNotNull().first(predicate) }
    }

    fun awaitConnectedAfter(previous: HomeTunnelStatus? = null): HomeTunnelStatus =
        awaitHomeStatus {
            val connected = it.state as? HomeTunnelState.Connected
            val oldHandshake = (previous?.state as? HomeTunnelState.Connected)?.lastHandshake
            connected != null &&
                (previous == null || it.revision > previous.revision) &&
                (oldHandshake == null || connected.lastHandshake > oldHandshake)
        }

    override fun close() {
        if (owned != original) replace(original)
    }
}
