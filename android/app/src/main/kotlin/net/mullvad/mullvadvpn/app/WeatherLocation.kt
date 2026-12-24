package net.mullvad.mullvadvpn.app

import android.content.Context
import android.location.LocationManager
import net.mullvad.mullvadvpn.feature.appicon.impl.decoy.WeatherLocation
import net.mullvad.mullvadvpn.lib.common.util.locationAccess

internal fun lastWeatherLocation(context: Context): WeatherLocation {
    if (!context.locationAccess().approximate) return WeatherLocation.PermissionRequired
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
