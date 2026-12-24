package net.mullvad.mullvadvpn.talpid

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import androidx.test.platform.app.InstrumentationRegistry
import net.mullvad.mullvadvpn.di.uiModule
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscationRepository
import net.mullvad.mullvadvpn.lib.model.PackageName
import org.koin.core.context.GlobalContext
import org.koin.core.context.loadKoinModules

/**
 * Runs [test] with [disguise] selected, then restores the original one. The app caches its disguise
 * in the injected repository, so changing it through another instance would leave the app stale.
 */
internal inline fun withDisguise(disguise: AppObfuscation, test: () -> Unit) {
    val instrumentation = InstrumentationRegistry.getInstrumentation()
    val context = instrumentation.targetContext
    val packageManager = context.packageManager
    // MainActivity loads this module, but the repository is needed before the activity starts.
    loadKoinModules(uiModule)
    val repository = GlobalContext.get().get<AppObfuscationRepository>()
    val original =
        AppObfuscationRepository(packageManager, PackageName(context.packageName))
            .currentAppObfuscation
            .value
    val aliasSettings =
        AppObfuscation.entries
            .map { ComponentName(context.packageName, it.className) }
            .associateWith(packageManager::getComponentEnabledSetting)
    try {
        instrumentation.runOnMainSync { repository.setAppObfuscation(disguise) }
        test()
    } finally {
        instrumentation.runOnMainSync {
            try {
                repository.setAppObfuscation(original)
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
    }
}

internal fun disguiseLauncher(context: Context, disguise: AppObfuscation): Intent =
    Intent(Intent.ACTION_MAIN).apply {
        component = ComponentName(context.packageName, disguise.className)
        addCategory(Intent.CATEGORY_LAUNCHER)
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    }
