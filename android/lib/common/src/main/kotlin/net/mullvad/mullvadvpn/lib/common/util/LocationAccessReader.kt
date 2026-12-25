package net.mullvad.mullvadvpn.lib.common.util

import android.Manifest.permission.ACCESS_BACKGROUND_LOCATION
import android.Manifest.permission.ACCESS_COARSE_LOCATION
import android.Manifest.permission.ACCESS_FINE_LOCATION
import android.content.Context
import android.content.pm.PackageManager
import android.location.LocationManager
import android.os.Build
import net.mullvad.mullvadvpn.lib.model.LocationAccess

/** Reads the current grants and Location switch; never asks for access. */
fun Context.locationAccess(): LocationAccess {
    fun granted(permission: String) =
        checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED
    return LocationAccess(
        coarse = granted(ACCESS_COARSE_LOCATION),
        fine = granted(ACCESS_FINE_LOCATION),
        background =
            Build.VERSION.SDK_INT < Build.VERSION_CODES.Q || granted(ACCESS_BACKGROUND_LOCATION),
        switchedOn = getSystemService(LocationManager::class.java).isLocationEnabled,
    )
}
