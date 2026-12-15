package net.mullvad.mullvadvpn.lib.repository

import arrow.core.Either
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import net.mullvad.mullvadvpn.lib.model.PrepareError
import net.mullvad.mullvadvpn.lib.model.Prepared

/** Per-owner consent continuation. All operations run on the owner's main dispatcher. */
class VpnPermissionGate(
    private val prepare: () -> Either<PrepareError, Prepared>,
    private val onPreparationError: suspend (PrepareError) -> Unit,
    private val onDenied: suspend () -> Unit,
) : AutoCloseable {
    private sealed interface Request {
        class Queued(val prompt: PrepareError.NotPrepared, val action: suspend () -> Unit) : Request

        class Launched(val action: (suspend () -> Unit)?) : Request

        data object Closed : Request
    }

    private val outstanding = MutableStateFlow<Request?>(null)
    val launched = outstanding.map { it is Request.Launched }.distinctUntilChanged()
    val isLaunched: Boolean
        get() = outstanding.value is Request.Launched

    suspend fun request(action: suspend () -> Unit) {
        if (isLaunched || outstanding.value == Request.Closed) return
        outstanding.value = null
        prepare()
            .fold(
                { error ->
                    if (error is PrepareError.NotPrepared) {
                        // Each emitted prompt owns its identity, even if prepare reused its result.
                        val prompt = error.copy()
                        outstanding.value = Request.Queued(prompt, action)
                        onPreparationError(prompt)
                    } else {
                        onPreparationError(error)
                    }
                },
                { action() },
            )
    }

    /** Claim the exact queued effect immediately before launching the Android UI. */
    fun markLaunched(prompt: PrepareError.NotPrepared): Boolean {
        val queued = outstanding.value as? Request.Queued
        if (queued == null || queued.prompt !== prompt) return false
        outstanding.value = Request.Launched(queued.action)
        return true
    }

    suspend fun complete(granted: Boolean) {
        val request = outstanding.value as? Request.Launched ?: return
        outstanding.value = null
        val action = request.action ?: return
        if (!granted) {
            onDenied()
        } else {
            prepare()
                .fold(
                    { error ->
                        // Recheck Android's permission without launching another activity.
                        if (error is PrepareError.NotPrepared) onDenied()
                        else onPreparationError(error)
                    },
                    { action() },
                )
        }
    }

    fun cancel() {
        when (outstanding.value) {
            // Android still owes this slot a result. Never give it to a replacement action.
            is Request.Launched -> outstanding.value = Request.Launched(action = null)
            is Request.Queued -> outstanding.value = null
            Request.Closed,
            null -> Unit
        }
    }

    fun launchFailed() {
        if (isLaunched) outstanding.value = null
    }

    override fun close() {
        outstanding.value = Request.Closed
    }
}
