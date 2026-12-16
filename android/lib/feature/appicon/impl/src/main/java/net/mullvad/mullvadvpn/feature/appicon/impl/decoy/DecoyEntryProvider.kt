package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ViewModelStoreOwner
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import androidx.navigation3.runtime.EntryProviderScope
import kotlinx.parcelize.Parcelize
import net.mullvad.mullvadvpn.core.NavKey2
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import net.mullvad.mullvadvpn.lib.common.util.openAppDetailsSettings
import net.mullvad.mullvadvpn.lib.ui.resource.R
import org.koin.androidx.compose.koinViewModel

internal enum class DecoyMode {
    Weather,
    Notes,
    Quote,
}

internal fun DecoySettings.sizeFor(mode: DecoyMode): DecoyTextSize =
    when (mode) {
        DecoyMode.Weather -> textSize
        DecoyMode.Notes -> notesTextSize
        DecoyMode.Quote -> quoteTextSize
    }

@Parcelize internal data class DecoyNavKey(val mode: DecoyMode) : NavKey2

@Parcelize internal data class DecoySettingsNavKey(val mode: DecoyMode) : NavKey2

@Parcelize internal data object QuoteEditorNavKey : NavKey2

internal fun activeDecoyMode(obfuscation: AppObfuscation): DecoyMode? =
    when (obfuscation) {
        AppObfuscation.WEATHER -> DecoyMode.Weather
        AppObfuscation.NOTES -> DecoyMode.Notes
        AppObfuscation.BROWSER -> DecoyMode.Quote
        else -> null
    }

fun decoyLaunchKey(obfuscation: AppObfuscation): NavKey2? =
    activeDecoyMode(obfuscation)?.let(::DecoyNavKey)

fun isDecoyDestination(key: NavKey2?): Boolean =
    key is DecoyNavKey || key is DecoySettingsNavKey || key == QuoteEditorNavKey

fun EntryProviderScope<NavKey2>.decoyEntries(
    navigator: Navigator,
    advancedSettings: NavKey2,
    documents: DecoyDocumentActions,
    notesOwner: ViewModelStoreOwner,
) {
    entry<DecoyNavKey> { key ->
        val onSettings = { navigator.navigate(DecoySettingsNavKey(key.mode)) }
        when (key.mode) {
            DecoyMode.Weather -> WeatherRoute(onSettings)
            DecoyMode.Notes -> {
                val viewModel: NotesDecoyViewModel = koinViewModel(viewModelStoreOwner = notesOwner)
                NotesRoute(
                    viewModel,
                    onSettings,
                    documents.exportNote,
                    documents.failure == key.mode,
                )
            }
            DecoyMode.Quote -> QuoteRoute(onSettings, documents.failure == key.mode)
        }
    }
    entry<DecoySettingsNavKey> { key ->
        val viewModel: DecoyViewModel = koinViewModel()
        val state by viewModel.uiState.collectAsStateWithLifecycle()
        DecoySettingsScreen(
            settings = state.settings,
            storageError = state.storageError,
            mode = key.mode,
            onTextSize = { viewModel.setTextSize(key.mode, it) },
            onBack = navigator::goBack,
            onAdvanced = { navigator.navigate(advancedSettings) },
        ) { currentSettings ->
            when (key.mode) {
                DecoyMode.Weather ->
                    WeatherDecoySettings(
                        settings = currentSettings,
                        onUnit = viewModel::setTemperatureUnit,
                        onSource = viewModel::setWeatherSource,
                        onSaveTemplate = viewModel::saveTemplate,
                    )
                DecoyMode.Notes ->
                    NotesSettings(
                        currentSettings.notesFont,
                        viewModel::setNotesFont,
                        documents.exportArchive,
                    )
                DecoyMode.Quote ->
                    QuoteSettings(
                        currentSettings.quoteFont,
                        viewModel::setQuoteFont,
                        documents.importQuotes,
                        documents.exportQuotes,
                    ) {
                        navigator.navigate(QuoteEditorNavKey)
                    }
            }
        }
    }
    entry<QuoteEditorNavKey> { QuoteEditor(navigator::goBack) }
}

@Composable
private fun WeatherRoute(onSettings: () -> Unit) {
    val viewModel: DecoyViewModel = koinViewModel()
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val context = LocalContext.current
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    LaunchedEffect(lifecycle, viewModel) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) { viewModel.observeWeather() }
    }
    DecoyScreen(title = stringResource(R.string.app_name_weather), onSettings = onSettings) {
        modifier ->
        WeatherDecoy(
            result = if (state.storageError) WeatherResult.UnableToFetch else state.weather,
            settings = state.settings,
            modifier = modifier,
            onOpenAppSettings = { context.openAppDetailsSettings() },
            onRefresh = viewModel::refreshWeather,
        )
    }
}
