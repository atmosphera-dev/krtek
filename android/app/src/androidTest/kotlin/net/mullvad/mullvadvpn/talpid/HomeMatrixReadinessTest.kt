package net.mullvad.mullvadvpn.talpid

import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull
import mullvad_daemon.management_interface.HomeTunnelStatus
import net.mullvad.mullvadvpn.lib.model.LocalBypassRule

internal class HomeMatrixReadinessTest(
    private val routes: () -> Set<String>?,
    private val homeStatus: suspend () -> HomeTunnelStatus,
) {
    fun captureRoutes(): Set<String> =
        checkNotNull(await { routes() }) { "Home matrix has no active VPN routes" }

    fun awaitLocalCapture(rule: LocalBypassRule) {
        // A broader existing route can cover this rule without a capture replacement.
        val prefixes = rule.cidrs.map { it.toString() }
        checkNotNull(
            await {
                routes()?.takeIf { applied ->
                    prefixes.all { prefix -> applied.any { CaptureReadiness.covers(it, prefix) } }
                }
            }
        ) {
            "Home matrix Local route coverage did not apply"
        }
    }

    fun awaitRestoredHome(expectedRoutes: Set<String>) {
        // Local's Inactive status can precede the actual Android handover. Read Home only
        // after the original routes are back; a direct RPC samples the current attempt,
        // including a retained carrier or a handshake in the same second as its predecessor.
        checkNotNull(
            await {
                if (routes() != expectedRoutes) return@await null
                homeStatus().takeIf { it.state is HomeTunnelStatus.State.LastHandshakeUnixSeconds }
            }
        ) {
            "Home matrix routes and current Home handshake did not become ready"
        }
    }

    private fun <T : Any> await(sample: suspend () -> T?): T? = runBlocking {
        withTimeoutOrNull(30_000) {
            var observed = sample()
            while (observed == null) {
                delay(100)
                observed = sample()
            }
            observed
        }
    }
}
