package net.mullvad.mullvadvpn.feature.settings.impl.tools

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Job
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.lib.model.DnsCheckAnswer
import net.mullvad.mullvadvpn.lib.model.ToolBlockReason
import net.mullvad.mullvadvpn.lib.model.ToolRoute
import net.mullvad.mullvadvpn.lib.model.ToolRouteKind

enum class PingMessage {
    LOOKUP_FAILED,
    PRIVATE_DNS,
    NETWORK_CHANGED,
}

data class PingState(
    val text: String = "",
    val running: Boolean = false,
    val invalid: Boolean = false,
    val destination: String? = null,
    val route: ToolRoute? = null,
    val probes: List<PingProbe> = emptyList(),
    val message: PingMessage? = null,
)

private const val PROBE_COUNT = 4

class PingViewModel
internal constructor(
    private val inspect: suspend (String) -> ToolRoute?,
    private val lookup: suspend (String) -> List<DnsCheckAnswer>?,
    private val probe: suspend (String) -> PingProbe,
) : ViewModel() {
    constructor(
        inspect: suspend (String) -> ToolRoute?,
        lookup: suspend (String) -> List<DnsCheckAnswer>?,
        ioDispatcher: CoroutineDispatcher,
    ) : this(inspect, lookup, { ip -> runPingProbe(ip, ioDispatcher) })

    private val state = MutableStateFlow(PingState())
    internal val uiState = state.asStateFlow()
    private var job: Job? = null

    fun edit(text: String) {
        if (!state.value.running && text != state.value.text) state.value = PingState(text = text)
    }

    fun start() {
        val current = state.value
        if (current.running) return
        val target = validatePingTarget(current.text)
        state.value =
            PingState(text = current.text, running = target != null, invalid = target == null)
        if (target != null) job = viewModelScope.launch { run(target) }
    }

    fun stop() {
        job?.cancel()
        state.update { it.copy(running = false) }
    }

    private suspend fun run(target: PingTarget) {
        val destination = resolve(target)
        if (destination != null) {
            val route = readRoute(destination)
            state.update { it.copy(destination = destination, route = route) }
            if (route.kind != ToolRouteKind.BLOCKED) recordProbes(destination, route)
        }
        state.update { it.copy(running = false) }
    }

    private suspend fun resolve(target: PingTarget): String? =
        when (target) {
            is PingTarget.Ip -> target.address
            is PingTarget.Domain -> {
                val answers = lookup(target.name).orEmpty()
                kotlin.coroutines.coroutineContext.ensureActive()
                resolvePingAddress(answers)
                    ?: run {
                        val blocked = answers.any {
                            it.route.blockReason == ToolBlockReason.PRIVATE_DNS
                        }
                        state.update {
                            it.copy(
                                message =
                                    if (blocked) PingMessage.PRIVATE_DNS
                                    else PingMessage.LOOKUP_FAILED
                            )
                        }
                        null
                    }
            }
        }

    private suspend fun readRoute(destination: String): ToolRoute =
        (inspect(destination) ?: ToolRoute()).also {
            kotlin.coroutines.coroutineContext.ensureActive()
        }

    private suspend fun recordProbes(destination: String, route: ToolRoute) {
        repeat(PROBE_COUNT) {
            if (readRoute(destination) != route) return networkChanged()
            val entry = probe(destination)
            kotlin.coroutines.coroutineContext.ensureActive()
            if (readRoute(destination) != route) return networkChanged()
            state.update { current -> current.copy(probes = current.probes + entry) }
        }
    }

    private fun networkChanged() {
        state.update { it.copy(message = PingMessage.NETWORK_CHANGED) }
    }
}
