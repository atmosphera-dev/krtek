package net.mullvad.mullvadvpn.talpid

import android.content.ComponentName
import android.content.Intent
import android.content.pm.PackageManager
import android.util.TypedValue
import android.view.ContextThemeWrapper
import androidx.test.platform.app.InstrumentationRegistry
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertTrue
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscationRepository
import net.mullvad.mullvadvpn.lib.common.util.openAppIntent
import net.mullvad.mullvadvpn.lib.model.PackageName
import net.mullvad.mullvadvpn.lib.ui.resource.R
import org.junit.jupiter.api.Test

/** Asks the real package manager what a start from a notification or the tile would show. */
class AppIdentityLaunchTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val packageManager = context.packageManager

    @Test
    fun openAppIntentShouldStartTheActiveIdentityWithItsOwnSplash() = restoringIcons {
        val repository = repository()
        // Created before any switch, like the intent of a notification that is already shown
        val intent = openAppIntent(context.packageName)

        AppObfuscation.entries.forEach { identity ->
            repository.setAppObfuscation(identity)

            val resolved = packageManager.resolveActivity(intent, PackageManager.MATCH_DEFAULT_ONLY)
            val activity = assertNotNull(resolved, identity.name).activityInfo
            assertEquals(identity.className, activity.name)
            assertEquals(identity.iconId, activity.iconResource)
            assertEquals(identity.labelId, activity.labelRes)
            assertEquals(identity.splashThemeId, activity.themeResource)
            assertEquals(identity.iconId, splashIcon(activity.themeResource), identity.name)
            assertEquals(listOf(identity.className), launcherIcons())
        }
    }

    @Test
    fun repairShouldBringBackAMissingLauncherIcon() = restoringIcons {
        AppObfuscation.entries.forEach { setIcon(it, enabled = false) }
        assertEquals(emptyList<String>(), launcherIcons())

        repository().repairLauncherIcon()

        assertEquals(listOf(AppObfuscation.DEFAULT.className), launcherIcons())
    }

    @Test
    fun repairShouldLeaveOneOfSeveralLauncherIcons() = restoringIcons {
        repository().setAppObfuscation(AppObfuscation.DEFAULT)
        setIcon(AppObfuscation.WEATHER, enabled = true)
        assertEquals(2, launcherIcons().size)

        repository().repairLauncherIcon()

        assertEquals(listOf(AppObfuscation.WEATHER.className), launcherIcons())
    }

    private fun repository() =
        AppObfuscationRepository(packageManager, PackageName(context.packageName))

    private fun setIcon(identity: AppObfuscation, enabled: Boolean) =
        packageManager.setComponentEnabledSetting(
            ComponentName(context.packageName, identity.className),
            if (enabled) {
                PackageManager.COMPONENT_ENABLED_STATE_ENABLED
            } else {
                PackageManager.COMPONENT_ENABLED_STATE_DISABLED
            },
            PackageManager.DONT_KILL_APP,
        )

    private fun launcherIcons(): List<String> =
        packageManager
            .queryIntentActivities(
                Intent(Intent.ACTION_MAIN)
                    .addCategory(Intent.CATEGORY_LAUNCHER)
                    .setPackage(context.packageName),
                0,
            )
            .map { it.activityInfo.name }

    private fun restoringIcons(test: () -> Unit) {
        val aliasSettings =
            AppObfuscation.entries
                .map { ComponentName(context.packageName, it.className) }
                .associateWith(packageManager::getComponentEnabledSetting)
        try {
            test()
        } finally {
            aliasSettings.forEach { (alias, state) ->
                packageManager.setComponentEnabledSetting(
                    alias,
                    state,
                    PackageManager.DONT_KILL_APP,
                )
            }
        }
    }

    private fun splashIcon(theme: Int): Int {
        val value = TypedValue()
        assertTrue(
            ContextThemeWrapper(context, theme)
                .theme
                .resolveAttribute(R.attr.windowSplashScreenAnimatedIcon, value, true)
        )
        return value.resourceId
    }
}
