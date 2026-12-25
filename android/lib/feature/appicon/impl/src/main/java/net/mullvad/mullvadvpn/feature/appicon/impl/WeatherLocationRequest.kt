package net.mullvad.mullvadvpn.feature.appicon.impl

import android.Manifest.permission.ACCESS_COARSE_LOCATION
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import net.mullvad.mullvadvpn.feature.appicon.impl.decoy.DecoyMode
import net.mullvad.mullvadvpn.feature.appicon.impl.decoy.activeDecoyMode
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import net.mullvad.mullvadvpn.lib.common.compose.rememberLocationAccess
import net.mullvad.mullvadvpn.lib.model.LocationAccess
import net.mullvad.mullvadvpn.lib.ui.component.dialog.TextActionDialog
import net.mullvad.mullvadvpn.lib.ui.resource.R

internal fun needsForecastLocation(target: AppObfuscation, access: LocationAccess): Boolean =
    activeDecoyMode(target) == DecoyMode.Weather && !access.approximate

/**
 * Asks for the forecast's location here, while Krtek's own settings are open: the Weather screen
 * must never show a prompt that names Krtek. Weather is selected whatever the answer is.
 */
@Composable
internal fun askForWeatherLocation(
    onSelected: (AppObfuscation) -> Unit
): (AppObfuscation) -> Unit {
    val access by rememberLocationAccess()
    var pending by rememberSaveable { mutableStateOf<AppObfuscation?>(null) }
    var prompted by rememberSaveable { mutableStateOf(false) }
    val finish = {
        val target = pending
        pending = null
        prompted = false
        if (target != null) onSelected(target)
    }
    val request =
        rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { finish() }
    if (pending != null && !prompted) {
        TextActionDialog(
            title = stringResource(R.string.weather_location_title),
            confirmLabel = stringResource(R.string.weather_location_allow),
            dismissLabel = stringResource(R.string.weather_location_skip),
            onConfirm = {
                prompted = true
                request.launch(ACCESS_COARSE_LOCATION)
            },
            onDismiss = finish,
            onDismissRequest = { pending = null },
        ) {
            Text(stringResource(R.string.weather_location_reason))
        }
    }
    return { target ->
        if (needsForecastLocation(target, access)) pending = target else onSelected(target)
    }
}
