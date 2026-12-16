package net.mullvad.mullvadvpn.app

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.location.LocationManager
import androidx.core.content.ContextCompat
import net.mullvad.mullvadvpn.feature.appicon.impl.decoy.WeatherLocation

internal fun lastWeatherLocation(context: Context): WeatherLocation {
    if (
        ContextCompat.checkSelfPermission(context, Manifest.permission.ACCESS_COARSE_LOCATION) !=
            PERMISSION_GRANTED &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.ACCESS_FINE_LOCATION) !=
                PERMISSION_GRANTED
    ) {
        return WeatherLocation.PermissionRequired
    }
    val providers =
        listOf(
            LocationManager.NETWORK_PROVIDER,
            LocationManager.PASSIVE_PROVIDER,
            LocationManager.GPS_PROVIDER,
        )
    val manager = context.getSystemService(LocationManager::class.java)
    val sample = providers.firstNotNullOfOrNull { provider ->
        runCatching { manager?.getLastKnownLocation(provider) }.getOrNull()
    }
    return sample?.let { WeatherLocation.Coordinates(it.latitude, it.longitude) }
        ?: WeatherLocation.Unavailable
}
