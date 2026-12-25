package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.koin.android.ext.koin.androidContext
import org.koin.core.module.dsl.viewModel
import org.koin.dsl.module

fun interface DecoyWeatherRequest {
    suspend fun fetch(url: String): String?
}

val decoyModule = module {
    single { DecoyPreferences(androidContext().filesDir) }
    single { NotesDatabase(androidContext()) }
    single { NotesEditor(get(), MainScope()) }
    single {
        val context = androidContext()
        QuoteStore(context.filesDir) {
            context.assets.open(QUOTE_FILE).bufferedReader().use { it.readText() }
        }
    }
    single { QuoteHistoryStore(androidContext().filesDir) }
    single { QuoteDraft() }
    single { DecoyDocuments(androidContext().contentResolver) }
    single { WeatherFetcher(get<DecoyWeatherLocation>()::read, get<DecoyWeatherRequest>()::fetch) }
    viewModel { DecoyViewModel(get(), get()) }
    viewModel { NotesDecoyViewModel(get()) }
    viewModel { QuoteDecoyViewModel(get(), get()) }
    viewModel { QuoteEditorViewModel(get(), get()) }
    viewModel { DecoyDocumentViewModel(get(), get(), get()) }
}

internal class DecoyViewModel(
    private val preferences: DecoyPreferences,
    private val fetcher: WeatherFetcher,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
) : ViewModel() {
    private val _storageError = MutableStateFlow(false)
    private val refresh = MutableStateFlow(0)
    private val _weather = MutableStateFlow<WeatherResult>(WeatherResult.Loading)
    val uiState =
        combine(preferences.settings, _storageError, _weather, ::DecoyUiState)
            .stateIn(viewModelScope, SharingStarted.WhileSubscribed(), DecoyUiState())

    init {
        store { preferences.load() }
    }

    fun setTextSize(mode: DecoyMode, value: DecoyTextSize) = changeSettings { settings ->
        when (mode) {
            DecoyMode.Weather -> settings.copy(textSize = value)
            DecoyMode.Notes -> settings.copy(notesTextSize = value)
            DecoyMode.Quote -> settings.copy(quoteTextSize = value)
        }
    }

    fun setNotesFont(value: DecoyFont) = changeSettings { it.copy(notesFont = value) }

    fun setQuoteFont(value: DecoyFont) = changeSettings { it.copy(quoteFont = value) }

    fun setTemperatureUnit(value: TemperatureUnit) = changeSettings {
        it.copy(temperatureUnit = value)
    }

    fun setWeatherSource(value: WeatherSource) = changeSettings { it.copy(weatherSource = value) }

    fun saveTemplate(template: String) {
        if (isValidWeatherTemplate(template)) {
            changeSettings { it.copy(customWeatherTemplate = template) }
        }
    }

    private fun changeSettings(block: (DecoySettings) -> DecoySettings) {
        store { preferences.update(block) }
    }

    private fun store(operation: () -> DecoySettings) {
        viewModelScope.launch {
            preferences.operations.withLock {
                _storageError.value = withContext(ioDispatcher) { runCatching(operation).isFailure }
            }
        }
    }

    fun refreshWeather() {
        // The forecast waits for the settings, so a failed load has to be retried first.
        if (_storageError.value) store { preferences.load() }
        refresh.update { it + 1 }
    }

    suspend fun observeWeather() {
        combine(preferences.settings.filterNotNull(), refresh) { settings, _ -> settings }
            .collectLatest { settings ->
                _weather.value = WeatherResult.Loading
                _weather.value = withContext(ioDispatcher) { fetcher.fetch(settings) }
            }
    }
}

internal data class DecoyUiState(
    val settings: DecoySettings? = null,
    val storageError: Boolean = false,
    val weather: WeatherResult = WeatherResult.Loading,
)
