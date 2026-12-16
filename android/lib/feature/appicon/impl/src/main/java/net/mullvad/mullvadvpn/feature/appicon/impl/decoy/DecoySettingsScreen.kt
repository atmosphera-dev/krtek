package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateBackIconButton
import net.mullvad.mullvadvpn.lib.ui.component.listitem.NavigationListItem
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SelectableListItem
import net.mullvad.mullvadvpn.lib.ui.component.text.ScreenDescription
import net.mullvad.mullvadvpn.lib.ui.component.textfield.CustomTextField
import net.mullvad.mullvadvpn.lib.ui.component.textfield.ErrorSupportingText
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.SectionHeading
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens

internal const val DECOY_ADVANCED_SETTINGS = "decoy-advanced-settings"

@Composable
internal fun DecoySettingsScreen(
    settings: DecoySettings?,
    storageError: Boolean,
    mode: DecoyMode,
    onTextSize: (DecoyTextSize) -> Unit,
    onBack: () -> Unit,
    onAdvanced: () -> Unit,
    modeSettings: @Composable (DecoySettings) -> Unit,
) {
    ScaffoldWithSmallTopBar(
        appBarTitle = stringResource(R.string.decoy_settings),
        navigationIcon = { NavigateBackIconButton(onNavigateBack = onBack) },
    ) { modifier ->
        Column(
            modifier = modifier.verticalScroll(rememberScrollState()).padding(Dimens.mediumPadding),
            verticalArrangement = Arrangement.spacedBy(Dimens.mediumPadding),
        ) {
            if (storageError) ScreenDescription(stringResource(R.string.decoy_settings_unavailable))
            if (settings != null) {
                DecoyChoiceGroup(
                    if (mode == DecoyMode.Weather) R.string.decoy_text_size
                    else R.string.decoy_font_size,
                    DecoyTextSize.entries,
                    settings.sizeFor(mode),
                    DecoyTextSize::labelRes,
                    onTextSize,
                )
                modeSettings(settings)
            }
            ListGroup {
                NavigationListItem(
                    title = stringResource(R.string.decoy_advanced_settings),
                    position = Position.Middle,
                    testTag = DECOY_ADVANCED_SETTINGS,
                    onClick = onAdvanced,
                )
            }
        }
    }
}

@Composable
internal fun DecoyFontSettings(font: DecoyFont, onFont: (DecoyFont) -> Unit) {
    DecoyChoiceGroup(R.string.decoy_font, DecoyFont.entries, font, DecoyFont::labelRes, onFont)
}

@Composable
internal fun WeatherDecoySettings(
    settings: DecoySettings,
    onUnit: (TemperatureUnit) -> Unit,
    onSource: (WeatherSource) -> Unit,
    onSaveTemplate: (String) -> Unit,
) {
    DecoyChoiceGroup(
        R.string.decoy_temperature_unit,
        TemperatureUnit.entries,
        settings.temperatureUnit,
        TemperatureUnit::labelRes,
        onUnit,
    )
    DecoyChoiceGroup(
        R.string.decoy_forecast_source,
        WeatherSource.entries,
        settings.weatherSource,
        WeatherSource::labelRes,
        onSource,
    )
    if (settings.weatherSource == WeatherSource.Custom) {
        WeatherUrlEditor(settings.customWeatherTemplate, onSaveTemplate)
    }
}

@Composable
private fun WeatherUrlEditor(savedTemplate: String, onSave: (String) -> Unit) {
    var input by rememberSaveable(savedTemplate) { mutableStateOf(savedTemplate) }
    var attempted by rememberSaveable { mutableStateOf(false) }
    val invalid = attempted && !isValidWeatherTemplate(input)
    val submit = {
        attempted = true
        if (isValidWeatherTemplate(input)) onSave(input)
    }
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        CustomTextField(
            value = input,
            keyboardType = KeyboardType.Uri,
            onValueChanged = { input = it },
            onSubmit = { _ -> submit() },
            labelText = stringResource(R.string.decoy_custom_url),
            placeholder = { Text(stringResource(R.string.decoy_custom_url_example)) },
            isValidValue = !invalid,
            isDigitsOnlyAllowed = false,
            supportingText = {
                if (invalid) ErrorSupportingText(stringResource(R.string.decoy_custom_url_error))
            },
        )
        PrimaryButton(text = stringResource(R.string.save), onClick = submit)
    }
}

@Composable
internal fun <T> DecoyChoiceGroup(
    title: Int,
    options: List<T>,
    selected: T,
    label: (T) -> Int,
    onSelect: (T) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        SectionHeading(stringResource(title))
        ListGroup {
            options.forEach { option ->
                SelectableListItem(
                    position = Position.Middle,
                    isSelected = option == selected,
                    title = stringResource(label(option)),
                    onClick = { onSelect(option) },
                )
            }
        }
    }
}

private fun DecoyTextSize.labelRes(): Int =
    when (this) {
        DecoyTextSize.Small -> R.string.decoy_text_small
        DecoyTextSize.Default -> R.string.decoy_text_default
        DecoyTextSize.Large -> R.string.decoy_text_large
    }

private fun DecoyFont.labelRes(): Int =
    when (this) {
        DecoyFont.Sans -> R.string.decoy_font_sans
        DecoyFont.Serif -> R.string.decoy_font_serif
        DecoyFont.Monospace -> R.string.decoy_font_monospace
        DecoyFont.Cursive -> R.string.decoy_font_cursive
    }

internal fun TemperatureUnit.labelRes(): Int =
    when (this) {
        TemperatureUnit.Celsius -> R.string.decoy_celsius
        TemperatureUnit.Fahrenheit -> R.string.decoy_fahrenheit
    }

internal fun WeatherSource.labelRes(): Int =
    when (this) {
        WeatherSource.OpenMeteo -> R.string.decoy_open_meteo
        WeatherSource.MetNorway -> R.string.decoy_met_norway
        WeatherSource.WttrIn -> R.string.decoy_wttr_in
        WeatherSource.Custom -> R.string.decoy_custom_url
    }
