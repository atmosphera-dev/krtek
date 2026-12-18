package net.mullvad.mullvadvpn.feature.home.impl.playground

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

private const val CycleHoldMillis = 2000L

/** Runs only against its supplied coroutine clock, including virtual time in tests. */
internal class PlaygroundSimulation(private val scope: CoroutineScope) {
    private val mutableState = MutableStateFlow(PlaygroundState())
    val state = mutableState.asStateFlow()
    private var cycle: Job? = null
    private val pending = mutableMapOf<PreviewTunnel, Job>()

    fun select(preset: PreviewPreset) {
        stopCycle()
        pending.remove(preset.tunnel)?.cancel()
        mutableState.update { it.copy(connections = togglePreviewOption(it.connections, preset)) }
    }

    fun toggle(tunnel: PreviewTunnel, enabled: Boolean) {
        stopCycle()
        pending.remove(tunnel)?.cancel()
        setLink(tunnel, if (enabled) PreviewLink.Connecting else PreviewLink.Off)
        if (enabled) {
            pending[tunnel] = scope.launch {
                delay(connectingMillis(state.value.connectingSeconds))
                setLink(tunnel, PreviewLink.Connected)
            }
        }
    }

    fun setAutoCycle(enabled: Boolean) {
        stopCycle()
        if (!enabled) return
        cancelPending()
        mutableState.update { it.copy(autoCycle = true) }
        show(PreviewConnections())
        cycle = scope.launch {
            while (isActive) {
                delay(CycleHoldMillis)
                show(PreviewConnections(mullvad = PreviewLink.Connecting))
                delay(connectingMillis(state.value.connectingSeconds))
                show(PreviewConnections(mullvad = PreviewLink.Connected))
                delay(CycleHoldMillis)
                show(PreviewConnections())
            }
        }
    }

    fun setLockdown(enabled: Boolean) = mutableState.update { it.copy(lockdown = enabled) }

    fun setShowStars(enabled: Boolean) = mutableState.update { it.copy(showStars = enabled) }

    fun setReduceMotion(enabled: Boolean) = mutableState.update { it.copy(reduceMotion = enabled) }

    fun setConnectingSeconds(seconds: Float) = mutableState.update {
        it.copy(connectingSeconds = seconds)
    }

    fun setAnimationSpeed(speed: Float) = mutableState.update { it.copy(animationSpeed = speed) }

    private fun setLink(tunnel: PreviewTunnel, link: PreviewLink) = mutableState.update {
        it.copy(connections = it.connections.withLink(tunnel, link))
    }

    private fun show(connections: PreviewConnections) = mutableState.update {
        it.copy(connections = connections)
    }

    private fun stopCycle() {
        cycle?.cancel()
        cycle = null
        mutableState.update { it.copy(autoCycle = false) }
    }

    private fun cancelPending() {
        pending.values.forEach { it.cancel() }
        pending.clear()
    }
}
