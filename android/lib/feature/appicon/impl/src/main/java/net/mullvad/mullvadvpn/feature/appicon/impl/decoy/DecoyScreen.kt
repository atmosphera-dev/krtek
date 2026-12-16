package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.CloudOff
import androidx.compose.material.icons.outlined.LocationOn
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material.icons.outlined.WbCloudy
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.isSpecified
import androidx.compose.ui.unit.sp
import java.text.NumberFormat
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.listitem.NavigationListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadCircularProgressIndicatorMedium
import net.mullvad.mullvadvpn.lib.ui.designsystem.OutlinedPanel
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.SectionHeading
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive

internal const val DECOY_GEAR = "decoy-settings-gear"
internal val DecoyActionIconSize = 20.dp
private val GearTargetSize = 48.dp
private val WeatherNoticeMaxWidth = 304.dp
private val WeatherRecoveryMinWidth = 160.dp
private val ForecastIconSize = 48.dp
private val ForecastConditionSize = 20.sp
private val ForecastConditionLineHeight = 28.sp

@Composable
internal fun DecoyScreen(
    title: String,
    onSettings: () -> Unit,
    navigationIcon: @Composable () -> Unit = {},
    bottomBar: @Composable () -> Unit = {},
    content: @Composable (Modifier) -> Unit,
) {
    ScaffoldWithSmallTopBar(
        appBarTitle = title,
        navigationIcon = navigationIcon,
        actions = { DecoyGearButton(onSettings) },
        bottomBar = bottomBar,
        content = content,
    )
}

@Composable
private fun DecoyGearButton(onSettings: () -> Unit) {
    IconButton(
        onClick = onSettings,
        modifier = Modifier.size(GearTargetSize).testTag(DECOY_GEAR),
        colors =
            IconButtonDefaults.iconButtonColors(
                containerColor = Color.Transparent,
                contentColor = MaterialTheme.colorScheme.onSurfaceVariant,
            ),
    ) {
        Icon(
            imageVector = Icons.Outlined.Settings,
            contentDescription = stringResource(R.string.settings),
            modifier = Modifier.size(DecoyActionIconSize),
        )
    }
}

@Composable
internal fun WeatherDecoy(
    result: WeatherResult,
    settings: DecoySettings?,
    modifier: Modifier,
    onOpenAppSettings: () -> Unit,
    onRefresh: () -> Unit,
) {
    val size = settings?.textSize ?: DecoyTextSize.Default
    Box(modifier.padding(Dimens.mediumPadding), contentAlignment = Alignment.Center) {
        when (result) {
            WeatherResult.Loading -> MullvadCircularProgressIndicatorMedium()
            WeatherResult.PermissionRequired ->
                DecoyEmptyState(
                    icon = Icons.Outlined.LocationOn,
                    tint = MaterialTheme.colorScheme.positive,
                    title = stringResource(R.string.decoy_location_required),
                    description = stringResource(R.string.decoy_location_explanation),
                    action = stringResource(R.string.decoy_open_app_settings),
                    size = size,
                    onAction = onOpenAppSettings,
                )
            WeatherResult.UnableToFetch ->
                DecoyEmptyState(
                    icon = Icons.Outlined.CloudOff,
                    tint = MaterialTheme.colorScheme.error,
                    title = stringResource(R.string.decoy_weather_unavailable),
                    description = stringResource(R.string.decoy_weather_error_explanation),
                    action = stringResource(R.string.try_again),
                    size = size,
                    onAction = onRefresh,
                )
            is WeatherResult.Ready ->
                WeatherForecastContent(
                    result = result,
                    source = settings?.weatherSource,
                    size = size,
                    modifier = Modifier.align(Alignment.TopCenter),
                    onRefresh = onRefresh,
                )
        }
    }
}

@Composable
private fun DecoyEmptyState(
    icon: ImageVector,
    tint: Color,
    title: String,
    description: String,
    action: String,
    size: DecoyTextSize,
    onAction: () -> Unit,
) {
    Column(
        modifier =
            Modifier.widthIn(max = WeatherNoticeMaxWidth).verticalScroll(rememberScrollState()),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
    ) {
        Icon(
            icon,
            contentDescription = null,
            modifier = Modifier.padding(bottom = Dimens.smallPadding).size(Dimens.mediumIconSize),
            tint = tint,
        )
        Text(
            text = title,
            style = MaterialTheme.typography.titleMedium.decoyScaled(size),
            textAlign = TextAlign.Center,
        )
        Text(
            text = description,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodyLarge.decoyScaled(size),
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(Dimens.smallPadding))
        PrimaryButton(
            text = action,
            modifier =
                Modifier.widthIn(min = WeatherRecoveryMinWidth)
                    .width(IntrinsicSize.Max)
                    .heightIn(min = Dimens.buttonHeight),
            onClick = onAction,
        )
    }
}

@Composable
private fun WeatherForecastContent(
    result: WeatherResult.Ready,
    source: WeatherSource?,
    size: DecoyTextSize,
    modifier: Modifier,
    onRefresh: () -> Unit,
) {
    val forecast = result.forecast
    val numbers = NumberFormat.getNumberInstance().apply { maximumFractionDigits = 1 }
    Column(
        modifier.verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(Dimens.mediumPadding),
    ) {
        OutlinedPanel(Modifier.fillMaxWidth()) {
            Column(
                Modifier.fillMaxWidth()
                    .padding(
                        start = Dimens.mediumPadding,
                        top = Dimens.largePadding,
                        end = Dimens.mediumPadding,
                        bottom = Dimens.mediumPadding,
                    ),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
            ) {
                Icon(
                    Icons.Outlined.WbCloudy,
                    contentDescription = null,
                    modifier = Modifier.size(ForecastIconSize),
                    tint = MaterialTheme.colorScheme.positive,
                )
                Text(
                    text = forecast.temperature.text(numbers, result.unit),
                    style = MaterialTheme.typography.displayLarge.decoyScaled(size),
                    textAlign = TextAlign.Center,
                )
                forecast.condition?.let {
                    Text(
                        text = it.label(),
                        style =
                            MaterialTheme.typography.bodyLarge
                                .copy(
                                    fontSize = ForecastConditionSize,
                                    lineHeight = ForecastConditionLineHeight,
                                    fontWeight = FontWeight.SemiBold,
                                )
                                .decoyScaled(size),
                        textAlign = TextAlign.Center,
                    )
                }
                if (source != null) {
                    Text(
                        text =
                            stringResource(
                                R.string.decoy_forecast_by,
                                stringResource(source.labelRes()),
                            ),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.bodyMedium.decoyScaled(size),
                        textAlign = TextAlign.Center,
                    )
                }
                PrimaryTextButton(
                    text = stringResource(R.string.decoy_refresh),
                    onClick = onRefresh,
                    leadingIcon = {
                        Icon(
                            Icons.Rounded.Refresh,
                            contentDescription = null,
                            modifier = Modifier.size(DecoyActionIconSize),
                        )
                    },
                )
            }
        }
        WeatherToday(forecast, result.unit, numbers)
    }
}

@Composable
private fun WeatherToday(forecast: WeatherForecast, unit: TemperatureUnit, numbers: NumberFormat) {
    if (!forecast.hasTodayMetrics()) return
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        SectionHeading(stringResource(R.string.decoy_today))
        ListGroup {
            WeatherMetric(R.string.decoy_high, forecast.high?.text(numbers, unit))
            WeatherMetric(R.string.decoy_low, forecast.low?.text(numbers, unit))
            WeatherMetric(
                R.string.decoy_humidity,
                forecast.humidity?.let {
                    stringResource(R.string.decoy_percent, numbers.format(it))
                },
            )
            WeatherMetric(
                R.string.decoy_wind,
                forecast.windKmh?.let {
                    stringResource(R.string.decoy_wind_kmh, numbers.format(it))
                },
            )
        }
    }
}

internal fun WeatherForecast.hasTodayMetrics(): Boolean =
    high != null || low != null || humidity != null || windKmh != null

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
