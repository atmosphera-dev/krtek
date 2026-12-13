package net.mullvad.mullvadvpn.lib.repository

import arrow.core.Either
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import net.mullvad.mullvadvpn.lib.model.PrepareError
import net.mullvad.mullvadvpn.lib.model.Prepared

/** Per-owner consent continuation. All operations run on the owner's main dispatcher. */
class VpnPermissionGate(
    private val prepare: () -> Either<PrepareError, Prepared>,
    private val onPreparationError: suspend (PrepareError) -> Unit,
    private val onDenied: suspend () -> Unit,
) : AutoCloseable {
    private val outstanding = MutableStateFlow(false)
    val pending = outstanding.asStateFlow()
    private var continuation: (suspend () -> Unit)? = null
    private var closed = false

    suspend fun request(action: suspend () -> Unit) {
        if (closed || outstanding.value) return
        prepare()
            .fold(
                { error ->
                    if (error is PrepareError.NotPrepared) {
                        continuation = action
                        outstanding.value = true
                    }
                    onPreparationError(error)
                },
                { action() },
            )
    }

    suspend fun complete(granted: Boolean) {
        if (closed || !outstanding.value) return
        val action = continuation
        continuation = null
        outstanding.value = false
        if (action == null) return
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
        // Android still owes this slot a result. Never give it to a replacement action.
        continuation = null
    }

    fun launchFailed() {
        continuation = null
        outstanding.value = false
    }

    override fun close() {
        closed = true
        continuation = null
        outstanding.value = false
    }
}
