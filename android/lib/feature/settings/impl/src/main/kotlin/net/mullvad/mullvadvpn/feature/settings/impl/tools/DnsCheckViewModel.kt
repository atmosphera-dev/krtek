package net.mullvad.mullvadvpn.feature.settings.impl.tools

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.lib.model.DnsCheckAnswer

data class DnsCheckState(
    val text: String = "",
    val running: Boolean = false,
    val invalid: Boolean = false,
    val answers: List<DnsCheckAnswer>? = null,
)

class DnsCheckViewModel(private val lookup: suspend (String) -> List<DnsCheckAnswer>?) :
    ViewModel() {
    private val state = MutableStateFlow(DnsCheckState())
    internal val uiState = state.asStateFlow()
    private var job: Job? = null

    fun edit(text: String) {
        if (!state.value.running && text != state.value.text)
            state.value = DnsCheckState(text = text)
    }

    fun start() {
        val current = state.value
        if (current.running) return
        val domain = validateDnsDomain(current.text)
        state.value =
            DnsCheckState(text = current.text, running = domain != null, invalid = domain == null)
        if (domain != null)
            job = viewModelScope.launch {
                val answers = lookup(domain).orEmpty()
                ensureActive()
                state.update { it.copy(running = false, answers = answers) }
            }
    }

    fun stop() {
        job?.cancel()
        state.update { it.copy(running = false) }
    }
}
