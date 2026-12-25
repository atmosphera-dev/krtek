package net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation

import android.content.ComponentName
import android.content.pm.PackageManager
import android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DEFAULT
import android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DISABLED
import android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_ENABLED
import android.os.Build
import io.mockk.EqMatcher
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkConstructor
import io.mockk.unmockkAll
import io.mockk.verify
import kotlin.test.assertFailsWith
import net.mullvad.mullvadvpn.lib.model.PackageName
import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test

class AppObfuscationRepositoryTest {
    /** What the system stores. It outlives the app, a new repository stands for a new process. */
    private val settings = mutableMapOf<String, Int>()
    private val iconsAfterEachChange = mutableListOf<Set<AppObfuscation>>()
    private var changesUntilKilled = Int.MAX_VALUE

    private val packageManager: PackageManager = mockk {
        every { getComponentEnabledSetting(any()) } answers
            { settings[firstArg<ComponentName>().className] ?: COMPONENT_ENABLED_STATE_DEFAULT }
        every { setComponentEnabledSetting(any(), any(), PackageManager.DONT_KILL_APP) } answers
            {
                if (changesUntilKilled-- == 0) throw ProcessKilled()
                settings[firstArg<ComponentName>().className] = secondArg()
                iconsAfterEachChange.add(icons())
            }
        every { setComponentEnabledSettings(any()) } returns Unit
    }

    @BeforeEach
    fun setup() {
        mockkConstructor(ComponentName::class)
        AppObfuscation.entries.forEach {
            every {
                constructedWith<ComponentName>(EqMatcher(PACKAGE), EqMatcher(it.className))
                    .className
            } returns it.className
        }
    }

    @AfterEach
    fun tearDown() {
        unmockkAll()
    }

    @Test
    fun `a switch should enable the chosen icon before it disables the old one`() {
        repository().setAppObfuscation(AppObfuscation.WEATHER)

        assertEquals(
            listOf(
                setOf(AppObfuscation.DEFAULT, AppObfuscation.WEATHER),
                setOf(AppObfuscation.WEATHER),
            ),
            iconsAfterEachChange,
        )
    }

    @Test
    fun `every switch should always leave an icon and end with the chosen one`() {
        AppObfuscation.entries.forEach { old ->
            AppObfuscation.entries.forEach { chosen ->
                iconsAfterEachChange.clear()
                enableIcons(old)
                val repository = repository()

                repository.setAppObfuscation(chosen)

                assertTrue(iconsAfterEachChange.none { it.isEmpty() }, "$old to $chosen")
                assertEquals(setOf(chosen), icons(), "$old to $chosen")
                assertEquals(chosen, repository.currentAppObfuscation.value)
            }
        }
    }

    @Test
    fun `a switch interrupted after any step should leave an icon and be repaired`() {
        AppObfuscation.entries.forEach { old ->
            (AppObfuscation.entries - old).forEach { chosen ->
                (0..1).forEach { steps ->
                    val case = "$old to $chosen, killed after $steps"
                    enableIcons(old)
                    val interrupted = repository()
                    changesUntilKilled = steps
                    assertFailsWith<ProcessKilled>(case) { interrupted.setAppObfuscation(chosen) }
                    changesUntilKilled = Int.MAX_VALUE
                    assertTrue(icons().isNotEmpty(), case)

                    val restarted = repository()
                    restarted.repairLauncherIcon()

                    assertEquals(setOf(restarted.currentAppObfuscation.value), icons(), case)
                    assertTrue(icons().single() in listOf(old, chosen), case)
                }
            }
        }
    }

    @Test
    fun `a repair interrupted after any step should leave an icon and finish next time`() {
        val several = listOf(AppObfuscation.DEFAULT, AppObfuscation.GAME, AppObfuscation.NOTES)
        (0..1).forEach { steps ->
            enableIcons(*several.toTypedArray())
            changesUntilKilled = steps
            assertFailsWith<ProcessKilled> { repository().repairLauncherIcon() }
            changesUntilKilled = Int.MAX_VALUE

            repository().repairLauncherIcon()

            assertEquals(setOf(AppObfuscation.NOTES), icons())
        }
    }

    @Test
    fun `a repair should bring Krtek back when no icon is left`() {
        enableIcons()

        val repository = repository()
        repository.repairLauncherIcon()

        assertEquals(setOf(AppObfuscation.DEFAULT), icons())
        assertEquals(AppObfuscation.DEFAULT, repository.currentAppObfuscation.value)
    }

    @Test
    fun `a repair should not change anything when one icon is enabled`() {
        repository().repairLauncherIcon()
        AppObfuscation.entries.forEach {
            enableIcons(it)
            repository().repairLauncherIcon()
            repository(sdkInt = Build.VERSION_CODES.TIRAMISU).repairLauncherIcon()
        }

        verify(exactly = 0) { packageManager.setComponentEnabledSetting(any(), any(), any()) }
        verify(exactly = 0) { packageManager.setComponentEnabledSettings(any()) }
    }

    @Test
    fun `a switch should be a single call where the system supports it`() {
        repository(sdkInt = Build.VERSION_CODES.TIRAMISU).setAppObfuscation(AppObfuscation.WEATHER)

        verify(exactly = 1) { packageManager.setComponentEnabledSettings(match { it.size == 2 }) }
        verify(exactly = 0) { packageManager.setComponentEnabledSetting(any(), any(), any()) }
    }

    @Test
    fun `changes should enable the chosen icon first and then disable every other`() {
        assertEquals(
            listOf(
                LauncherIconChange(AppObfuscation.NOTES, enable = true),
                LauncherIconChange(AppObfuscation.DEFAULT, enable = false),
                LauncherIconChange(AppObfuscation.GAME, enable = false),
            ),
            launcherIconChanges(
                enabled = listOf(AppObfuscation.DEFAULT, AppObfuscation.GAME),
                chosen = AppObfuscation.NOTES,
            ),
        )
    }

    @Test
    fun `the strongest disguise should be kept when several icons are enabled`() {
        assertEquals(
            AppObfuscation.WEATHER,
            identityToKeep(
                listOf(AppObfuscation.DEFAULT, AppObfuscation.GAME, AppObfuscation.WEATHER)
            ),
        )
        assertEquals(
            AppObfuscation.GAME,
            identityToKeep(listOf(AppObfuscation.HELMET_SKY_BLUE, AppObfuscation.GAME)),
        )
        assertEquals(AppObfuscation.DEFAULT, identityToKeep(emptyList()))
    }

    private fun repository(sdkInt: Int = Build.VERSION_CODES.S_V2) =
        AppObfuscationRepository(packageManager, PackageName(PACKAGE), sdkInt)

    private fun enableIcons(vararg identities: AppObfuscation) {
        AppObfuscation.entries.forEach {
            settings[it.className] =
                if (it in identities) {
                    COMPONENT_ENABLED_STATE_ENABLED
                } else {
                    COMPONENT_ENABLED_STATE_DISABLED
                }
        }
    }

    /** The launcher icons, with the defaults of the manifest. */
    private fun icons(): Set<AppObfuscation> =
        AppObfuscation.entries
            .filter {
                when (settings[it.className]) {
                    null -> it == AppObfuscation.DEFAULT
                    else -> settings[it.className] == COMPONENT_ENABLED_STATE_ENABLED
                }
            }
            .toSet()

    private class ProcessKilled : RuntimeException()

    private companion object {
        const val PACKAGE = "example.client"
    }
}
