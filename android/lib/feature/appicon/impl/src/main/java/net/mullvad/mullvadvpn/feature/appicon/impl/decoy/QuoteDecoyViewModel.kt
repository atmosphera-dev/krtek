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
import kotlinx.coroutines.withContext

internal data class QuoteScreenState(
    val days: List<DailyQuote> = emptyList(),
    val index: Int = days.lastIndex,
    val loading: Boolean = true,
    val error: Boolean = false,
) {
    val selected: DailyQuote?
        get() = days.getOrNull(index)

    val hasPrevious: Boolean
        get() = index > 0

    val hasNext: Boolean
        get() = index < days.lastIndex
}

internal class QuoteDecoyViewModel(
    private val quotes: QuoteStore,
    private val history: QuoteHistoryStore,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
) : ViewModel() {
    private val state = MutableStateFlow(QuoteScreenState())
    val uiState = state.asStateFlow()

    suspend fun loadToday() {
        val result =
            withContext(ioDispatcher) {
                runCatching { history.openToday(LocalDate.now()) { parseQuotes(quotes.read()) } }
            }
        state.value =
            QuoteScreenState(
                days = result.getOrDefault(emptyList()),
                loading = false,
                error = result.isFailure,
            )
    }

    fun browse(delta: Int) {
        state.update { current ->
            current.copy(index = shiftQuoteIndex(current.index, delta, current.days.size))
        }
    }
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
