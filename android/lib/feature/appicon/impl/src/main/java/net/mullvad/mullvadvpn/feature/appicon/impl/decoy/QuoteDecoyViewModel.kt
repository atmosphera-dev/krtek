package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import java.time.LocalDate
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

internal data class QuoteScreenState(
    val days: List<DailyQuote> = emptyList(),
    val index: Int = days.lastIndex,
    val loading: Boolean = true,
    val error: Boolean = false,
    val canPickEarlier: Boolean = false,
) {
    val selected: DailyQuote?
        get() = days.getOrNull(index)

    val hasPrevious: Boolean
        get() = index > 0 || canPickBeforeSelected

    val hasNext: Boolean
        get() = index < days.lastIndex

    val canPickBeforeSelected: Boolean
        get() = index == 0 && canPickEarlier
}

internal class QuoteDecoyViewModel(
    private val quotes: QuoteStore,
    private val history: QuoteHistoryStore,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
) : ViewModel() {
    private val state = MutableStateFlow(QuoteScreenState())
    val uiState = state.asStateFlow()
    private val operations = Mutex()

    suspend fun loadToday() = operations.withLock {
        state.value =
            withContext(ioDispatcher) {
                val available = runCatching(::availableQuotes)
                val days = runCatching {
                    history.openToday(LocalDate.now()) { available.getOrThrow() }
                }
                QuoteScreenState(
                    days = days.getOrDefault(emptyList()),
                    loading = false,
                    error = days.isFailure,
                    canPickEarlier = !available.getOrNull().isNullOrEmpty(),
                )
            }
    }

    fun browse(delta: Int) {
        viewModelScope.launch {
            operations.withLock {
                val current = state.value
                val earliest = current.selected
                state.value =
                    if (delta < 0 && current.canPickBeforeSelected && earliest != null) {
                        pickDayBefore(current, earliest)
                    } else {
                        val index = shiftQuoteIndex(current.index, delta, current.days.size)
                        current.copy(index = index, error = false)
                    }
            }
        }
    }

    private suspend fun pickDayBefore(
        current: QuoteScreenState,
        earliest: DailyQuote,
    ): QuoteScreenState {
        val picked =
            withContext(ioDispatcher) {
                runCatching { history.openDayBefore(earliest, ::availableQuotes) }
            }
        val day = picked.getOrNull()
        return current.copy(
            days = listOfNotNull(day) + current.days,
            error = picked.isFailure,
            canPickEarlier = day != null || picked.isFailure,
        )
    }

    private fun availableQuotes(): List<DecoyQuote> = parseQuotes(quotes.read())
}

internal class QuoteDraft {
    val text = MutableStateFlow<String?>(null)
}

internal data class QuoteEditorUiState(
    val text: String? = null,
    val dirty: Boolean = false,
    val error: Boolean = false,
    val saving: Boolean = false,
)

internal class QuoteEditorViewModel(
    private val quotes: QuoteStore,
    private val draft: QuoteDraft,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
) : ViewModel() {
    private val state = MutableStateFlow(QuoteEditorUiState())
    val uiState = state.asStateFlow()
    private var original: String? = null

    init {
        viewModelScope.launch {
            val result = withContext(ioDispatcher) { runCatching(quotes::read) }
            original = result.getOrNull()
            val value = draft.text.value ?: original
            state.value =
                QuoteEditorUiState(
                    text = value,
                    dirty = value != original,
                    error = result.isFailure,
                )
        }
    }

    fun edit(value: String) {
        draft.text.value = value.takeIf { it != original }
        state.update { it.copy(text = value, dirty = value != original) }
    }

    fun save(afterSave: () -> Unit) {
        val value = state.value.text ?: return
        if (state.value.saving) return
        state.update { it.copy(saving = true) }
        viewModelScope.launch {
            val result = withContext(ioDispatcher) { runCatching { quotes.save(value) } }
            state.update { it.copy(error = result.isFailure, saving = false) }
            if (result.isSuccess) {
                original = value
                discard()
                afterSave()
            }
        }
    }

    fun discard() {
        draft.text.value = null
        state.update { it.copy(dirty = false) }
    }
}
