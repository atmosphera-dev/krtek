package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.isSpecified
import java.text.NumberFormat
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.listitem.NavigationListItem
import net.mullvad.mullvadvpn.lib.ui.component.text.ScreenDescription
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.OutlinedPanel
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens

internal const val DECOY_GEAR = "decoy-settings-gear"

@Composable
internal fun DecoyScreen(
    title: String,
    onSettings: () -> Unit,
    navigationIcon: @Composable () -> Unit = {},
    content: @Composable (Modifier) -> Unit,
) {
    ScaffoldWithSmallTopBar(
        appBarTitle = title,
        navigationIcon = navigationIcon,
        actions = {
            IconButton(onClick = onSettings, modifier = Modifier.testTag(DECOY_GEAR)) {
                Icon(
                    imageVector = Icons.Rounded.Settings,
                    contentDescription = stringResource(R.string.settings),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.5f),
                )
            }
        },
        content = content,
    )
}

@Composable
internal fun DecoyScrollColumn(modifier: Modifier, content: @Composable () -> Unit) {
    Column(
        modifier = modifier.verticalScroll(rememberScrollState()).padding(Dimens.mediumPadding),
        verticalArrangement = Arrangement.spacedBy(Dimens.mediumPadding),
    ) {
        content()
    }
}

@Composable
internal fun WeatherDecoy(result: WeatherResult, settings: DecoySettings?, onRefresh: () -> Unit) {
    val size = settings?.textSize ?: DecoyTextSize.Default
    val titleStyle = MaterialTheme.typography.displaySmall.decoyScaled(size)
    val bodyStyle = MaterialTheme.typography.bodyLarge.decoyScaled(size)
    when (result) {
        WeatherResult.Loading -> CircularProgressIndicator()
        WeatherResult.PermissionRequired ->
            OutlinedPanel(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(Dimens.mediumPadding)) {
                    Text(stringResource(R.string.decoy_location_required), style = titleStyle)
                    ScreenDescription(
                        text = stringResource(R.string.decoy_location_explanation),
                        style = bodyStyle,
                    )
                }
            }
        WeatherResult.UnableToFetch ->
            OutlinedPanel(Modifier.fillMaxWidth()) {
                Column(
                    Modifier.padding(Dimens.mediumPadding),
                    verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
                ) {
                    Text(stringResource(R.string.decoy_weather_unavailable), style = titleStyle)
                    PrimaryButton(text = stringResource(R.string.try_again), onClick = onRefresh)
                }
            }
        is WeatherResult.Ready ->
            WeatherForecastContent(
                result,
                settings?.weatherSource,
                titleStyle,
                bodyStyle,
                onRefresh,
            )
    }
}

@Composable
private fun WeatherForecastContent(
    result: WeatherResult.Ready,
    source: WeatherSource?,
    titleStyle: TextStyle,
    bodyStyle: TextStyle,
    onRefresh: () -> Unit,
) {
    val forecast = result.forecast
    val numbers = NumberFormat.getNumberInstance().apply { maximumFractionDigits = 1 }
    OutlinedPanel(Modifier.fillMaxWidth()) {
        Column(
            Modifier.padding(Dimens.mediumPadding),
            verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
        ) {
            Text(forecast.temperature.text(numbers, result.unit), style = titleStyle)
            forecast.condition?.let { Text(it.label(), style = bodyStyle) }
            if (source != null) {
                ScreenDescription(
                    text =
                        stringResource(
                            R.string.decoy_forecast_by,
                            stringResource(source.labelRes()),
                        )
                )
            }
            PrimaryTextButton(text = stringResource(R.string.decoy_refresh), onClick = onRefresh)
        }
    }
    ListGroup {
        WeatherMetric(R.string.decoy_high, forecast.high?.text(numbers, result.unit))
        WeatherMetric(R.string.decoy_low, forecast.low?.text(numbers, result.unit))
        WeatherMetric(
            R.string.decoy_humidity,
            forecast.humidity?.let { stringResource(R.string.decoy_percent, numbers.format(it)) },
        )
        WeatherMetric(
            R.string.decoy_wind,
            forecast.windKmh?.let { stringResource(R.string.decoy_wind_kmh, numbers.format(it)) },
        )
    }
}

@Composable
private fun WeatherMetric(label: Int, value: String?) {
    if (value == null) return
    NavigationListItem(
        position = Position.Middle,
        title = stringResource(label),
        trailingValue = value,
        onClick = null,
    )
}

@Composable
private fun Double.text(numbers: NumberFormat, unit: TemperatureUnit): String =
    stringResource(
        R.string.decoy_temperature,
        numbers.format(this),
        stringResource(unit.labelRes()),
    )

@Composable
private fun WeatherCondition.label(): String =
    when (this) {
        is WeatherCondition.Label -> text
        is WeatherCondition.Wmo -> stringResource(wmoConditionRes(code))
    }

internal fun TextStyle.decoyScaled(size: DecoyTextSize): TextStyle {
    val scale = decoyTextScale(size)
    return copy(
        fontSize = if (fontSize.isSpecified) fontSize * scale else fontSize,
        lineHeight = if (lineHeight.isSpecified) lineHeight * scale else lineHeight,
    )
}

internal fun wmoConditionRes(code: Int): Int = wmoLabels[code] ?: R.string.decoy_unknown_conditions

private val wmoLabels =
    mapOf(
        0 to R.string.decoy_clear_sky,
        1 to R.string.decoy_mainly_clear,
        2 to R.string.decoy_partly_cloudy,
        3 to R.string.decoy_overcast,
        45 to R.string.decoy_fog,
        48 to R.string.decoy_rime_fog,
        51 to R.string.decoy_drizzle,
        53 to R.string.decoy_drizzle,
        55 to R.string.decoy_drizzle,
        56 to R.string.decoy_freezing_drizzle,
        57 to R.string.decoy_freezing_drizzle,
        61 to R.string.decoy_rain,
        63 to R.string.decoy_rain,
        65 to R.string.decoy_rain,
        66 to R.string.decoy_freezing_rain,
        67 to R.string.decoy_freezing_rain,
        71 to R.string.decoy_snow,
        73 to R.string.decoy_snow,
        75 to R.string.decoy_snow,
        77 to R.string.decoy_snow_grains,
        80 to R.string.decoy_rain_showers,
        81 to R.string.decoy_rain_showers,
        82 to R.string.decoy_rain_showers,
        85 to R.string.decoy_snow_showers,
        86 to R.string.decoy_snow_showers,
        95 to R.string.decoy_thunderstorm,
        96 to R.string.decoy_thunderstorm_hail,
        97 to R.string.decoy_thunderstorm,
        99 to R.string.decoy_thunderstorm_hail,
    )
