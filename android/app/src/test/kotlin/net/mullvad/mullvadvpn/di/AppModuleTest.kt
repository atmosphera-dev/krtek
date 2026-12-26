package net.mullvad.mullvadvpn.di

import android.content.Context
import android.content.pm.PackageManager
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscationRepository
import org.junit.jupiter.api.Test
import org.koin.android.ext.koin.androidContext
import org.koin.dsl.koinApplication

class AppModuleTest {
    @Test
    fun `launcher icon repair should work without the modules of the UI`() {
        val packageManager: PackageManager = mockk {
            every { getComponentEnabledSetting(any()) } returns
                PackageManager.COMPONENT_ENABLED_STATE_DISABLED
            every { setComponentEnabledSetting(any(), any(), any()) } returns Unit
        }
        val context: Context = mockk {
            every { this@mockk.packageManager } returns packageManager
            every { packageName } returns "example.client"
        }
        val koin = koinApplication { androidContext(context) }.koin
        koin.loadModules(listOf(appModule))

        koin.get<AppObfuscationRepository>().repairLauncherIcon()

        verify(exactly = 1) {
            packageManager.setComponentEnabledSetting(
                any(),
                PackageManager.COMPONENT_ENABLED_STATE_ENABLED,
                PackageManager.DONT_KILL_APP,
            )
        }
    }
}
