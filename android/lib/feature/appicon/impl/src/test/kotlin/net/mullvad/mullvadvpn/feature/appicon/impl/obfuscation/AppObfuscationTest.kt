package net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation

import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.color.AppAccent
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.w3c.dom.Element

@OptIn(ExperimentalCoroutinesApi::class)
class AppObfuscationTest {
    @Test
    fun `each icon choice should have distinct resources and a stable alias`() {
        val entries = AppObfuscation.entries
        assertEquals(17, entries.size)
        assertEquals(entries.size, entries.map { it.className }.toSet().size)
        assertEquals(entries.size, entries.map { it.iconId }.toSet().size)
        assertEquals(entries.size, entries.map { it.bannerId }.toSet().size)
        assertEquals(entries.size, entries.map { it.accessibilityLabelId }.toSet().size)
    }

    @Test
    fun `each icon choice should match its launcher alias resources`() {
        val document =
            DocumentBuilderFactory.newInstance()
                .newDocumentBuilder()
                .parse(File("src/main/AndroidManifest.xml"))
        val nodes = document.getElementsByTagName("activity-alias")
        val aliases = (0 until nodes.length).map { nodes.item(it) as Element }
        assertEquals(AppObfuscation.entries.size, aliases.size)

        AppObfuscation.entries.forEach { entry ->
            val expected = expectedResources(entry)
            val aliasName =
                "net.mullvad.mullvadvpn.feature.appearance.impl.obfuscation.MainActivityAlt" +
                    expected.aliasSuffix
            assertEquals(aliasName, entry.className)
            assertEquals(expected.iconId, entry.iconId)
            assertEquals(expected.bannerId, entry.bannerId)
            assertEquals(expected.labelId, entry.labelId)

            val alias = aliases.single { it.getAttribute("android:name") == aliasName }
            assertEquals(
                "@mipmap/ic_launcher${expected.resourceSuffix}",
                alias.getAttribute("android:icon"),
            )
            assertEquals(
                "@mipmap/ic_banner${expected.resourceSuffix}",
                alias.getAttribute("android:banner"),
            )
            assertEquals("@string/${expected.labelName}", alias.getAttribute("android:label"))
            assertEquals(
                (entry == AppObfuscation.DEFAULT).toString(),
                alias.getAttribute("android:enabled"),
            )
            assertEquals("true", alias.getAttribute("android:exported"))
            assertEquals(
                listOf(
                    "android.intent.action.MAIN",
                    "android.service.quicksettings.action.QS_TILE_PREFERENCES",
                    "net.mullvad.mullvadvpn.request_vpn_permission",
                ),
                alias.intentNames("action"),
            )
            assertEquals(
                listOf(
                    "android.intent.category.DEFAULT",
                    "android.intent.category.LAUNCHER",
                    "android.intent.category.LEANBACK_LAUNCHER",
                ),
                alias.intentNames("category"),
            )
        }
    }

    @Test
    fun `gallery should group choices in their advertised tier order`() {
        val sections = obfuscationSections(AppObfuscation.entries)
        assertEquals(AppObfuscation.DEFAULT, sections.default)
        assertEquals(
            listOf(
                AppObfuscation.HELMET_FLAME_RED,
                AppObfuscation.HELMET_TANGERINE_ORANGE,
                AppObfuscation.HELMET_FLAMINGO_PINK,
                AppObfuscation.HELMET_GRAPE_PURPLE,
                AppObfuscation.HELMET_SKY_BLUE,
                AppObfuscation.HELMET_GRASS_GREEN,
                AppObfuscation.HELMET_BARK_BROWN,
                AppObfuscation.HELMET_OBSIDIAN_BLACK,
                AppObfuscation.HELMET_ASH_GRAY,
                AppObfuscation.HELMET_CLOUD_WHITE,
            ),
            sections.helmetColors,
        )
        assertEquals(
            listOf(AppObfuscation.GAME, AppObfuscation.NINJA, AppObfuscation.MOLESKIN),
            sections.lightDisguises,
        )
        assertEquals(
            listOf(AppObfuscation.WEATHER, AppObfuscation.NOTES, AppObfuscation.BROWSER),
            sections.strongestDisguises,
        )
    }

    @Test
    fun `only choices that change the first screen should require a warning`() {
        val changedFirstScreen =
            setOf(AppObfuscation.WEATHER, AppObfuscation.NOTES, AppObfuscation.BROWSER)
        assertEquals(
            changedFirstScreen,
            AppObfuscation.entries.filter(::requiresFirstScreenWarning).toSet(),
        )
    }

    @Test
    fun `only disguises should count as such and open advanced initially`() {
        val disguises =
            setOf(
                AppObfuscation.GAME,
                AppObfuscation.NINJA,
                AppObfuscation.MOLESKIN,
                AppObfuscation.WEATHER,
                AppObfuscation.NOTES,
                AppObfuscation.BROWSER,
            )
        AppObfuscation.entries.forEach { entry ->
            assertEquals(entry in disguises, initialAdvancedExpanded(entry), entry.name)
            assertEquals(entry in disguises, isDisguise(entry), entry.name)
        }
        assertFalse(initialAdvancedExpanded(null))
    }

    @Test
    fun `only helmet colors should replace the default app accent`() {
        val helmetAccents =
            mapOf(
                AppObfuscation.HELMET_FLAME_RED to AppAccent.FlameRed,
                AppObfuscation.HELMET_TANGERINE_ORANGE to AppAccent.TangerineOrange,
                AppObfuscation.HELMET_FLAMINGO_PINK to AppAccent.FlamingoPink,
                AppObfuscation.HELMET_GRAPE_PURPLE to AppAccent.GrapePurple,
                AppObfuscation.HELMET_SKY_BLUE to AppAccent.SkyBlue,
                AppObfuscation.HELMET_GRASS_GREEN to AppAccent.GrassGreen,
                AppObfuscation.HELMET_BARK_BROWN to AppAccent.BarkBrown,
                AppObfuscation.HELMET_OBSIDIAN_BLACK to AppAccent.ObsidianBlack,
                AppObfuscation.HELMET_ASH_GRAY to AppAccent.AshGray,
                AppObfuscation.HELMET_CLOUD_WHITE to AppAccent.CloudWhite,
            )
        assertEquals(AppAccent.entries.toSet() - AppAccent.Default, helmetAccents.values.toSet())
        AppObfuscation.entries.forEach { entry ->
            assertEquals(helmetAccents[entry] ?: AppAccent.Default, entry.accent, entry.name)
        }
    }

    @Test
    fun `only helmet colors should provide their matching mascot overlay`() {
        val overlays =
            mapOf(
                AppObfuscation.HELMET_FLAME_RED to R.drawable.main_mascot_helmet_flame_red,
                AppObfuscation.HELMET_TANGERINE_ORANGE to
                    R.drawable.main_mascot_helmet_tangerine_orange,
                AppObfuscation.HELMET_FLAMINGO_PINK to R.drawable.main_mascot_helmet_flamingo_pink,
                AppObfuscation.HELMET_GRAPE_PURPLE to R.drawable.main_mascot_helmet_grape_purple,
                AppObfuscation.HELMET_SKY_BLUE to R.drawable.main_mascot_helmet_sky_blue,
                AppObfuscation.HELMET_GRASS_GREEN to R.drawable.main_mascot_helmet_grass_green,
                AppObfuscation.HELMET_BARK_BROWN to R.drawable.main_mascot_helmet_bark_brown,
                AppObfuscation.HELMET_OBSIDIAN_BLACK to
                    R.drawable.main_mascot_helmet_obsidian_black,
                AppObfuscation.HELMET_ASH_GRAY to R.drawable.main_mascot_helmet_ash_gray,
                AppObfuscation.HELMET_CLOUD_WHITE to R.drawable.main_mascot_helmet_cloud_white,
            )
        assertEquals(10, overlays.values.toSet().size)
        AppObfuscation.entries.forEach { entry ->
            assertEquals(overlays[entry], entry.mascotHelmetRes, entry.name)
        }
    }

    @Test
    fun `identity change should only be reported when another identity becomes active`() = runTest {
        val identity = MutableStateFlow(AppObfuscation.DEFAULT)
        val change = launch { identity.awaitIdentityChange() }

        runCurrent()
        identity.value = AppObfuscation.DEFAULT
        runCurrent()
        assertTrue(change.isActive)

        identity.value = AppObfuscation.NOTES
        runCurrent()
        assertTrue(change.isCompleted)
    }

    private fun Element.intentNames(tag: String): List<String> {
        val nodes = getElementsByTagName(tag)
        return (0 until nodes.length).map {
            (nodes.item(it) as Element).getAttribute("android:name")
        }
    }

    private fun expectedResources(entry: AppObfuscation): Resources =
        when (entry) {
            AppObfuscation.DEFAULT ->
                Resources(
                    "Default",
                    "",
                    "app_name",
                    R.mipmap.ic_launcher,
                    R.mipmap.ic_banner,
                    R.string.app_name,
                )
            AppObfuscation.GAME ->
                Resources(
                    "Game",
                    "_game",
                    "app_name_game",
                    R.mipmap.ic_launcher_game,
                    R.mipmap.ic_banner_game,
                    R.string.app_name_game,
                )
            AppObfuscation.NINJA ->
                Resources(
                    "Ninja",
                    "_ninja",
                    "app_name_ninja",
                    R.mipmap.ic_launcher_ninja,
                    R.mipmap.ic_banner_ninja,
                    R.string.app_name_ninja,
                )
            AppObfuscation.MOLESKIN ->
                Resources(
                    "Moleskin",
                    "_moleskin",
                    "app_name_moleskin",
                    R.mipmap.ic_launcher_moleskin,
                    R.mipmap.ic_banner_moleskin,
                    R.string.app_name_moleskin,
                )
            AppObfuscation.WEATHER ->
                Resources(
                    "Weather",
                    "_weather",
                    "app_name_weather",
                    R.mipmap.ic_launcher_weather,
                    R.mipmap.ic_banner_weather,
                    R.string.app_name_weather,
                )
            AppObfuscation.NOTES ->
                Resources(
                    "Notes",
                    "_notes",
                    "app_name_notes",
                    R.mipmap.ic_launcher_notes,
                    R.mipmap.ic_banner_notes,
                    R.string.app_name_notes,
                )
            AppObfuscation.BROWSER ->
                Resources(
                    "Browser",
                    "_browser",
                    "app_name_quote_of_the_day",
                    R.mipmap.ic_launcher_browser,
                    R.mipmap.ic_banner_browser,
                    R.string.app_name_quote_of_the_day,
                )
            AppObfuscation.HELMET_FLAME_RED,
            AppObfuscation.HELMET_TANGERINE_ORANGE,
            AppObfuscation.HELMET_FLAMINGO_PINK,
            AppObfuscation.HELMET_GRAPE_PURPLE,
            AppObfuscation.HELMET_SKY_BLUE,
            AppObfuscation.HELMET_GRASS_GREEN,
            AppObfuscation.HELMET_BARK_BROWN,
            AppObfuscation.HELMET_OBSIDIAN_BLACK,
            AppObfuscation.HELMET_ASH_GRAY,
            AppObfuscation.HELMET_CLOUD_WHITE -> {
                val slug = entry.name.lowercase()
                val alias =
                    slug.split('_').joinToString("") { it.replaceFirstChar(Char::uppercase) }
                assertEquals(
                    R.string::class.java.getField(slug).getInt(null),
                    entry.accessibilityLabelId,
                )
                Resources(
                    alias,
                    "_$slug",
                    "app_name",
                    R.mipmap::class.java.getField("ic_launcher_$slug").getInt(null),
                    R.mipmap::class.java.getField("ic_banner_$slug").getInt(null),
                    R.string.app_name,
                )
            }
        }

    private data class Resources(
        val aliasSuffix: String,
        val resourceSuffix: String,
        val labelName: String,
        val iconId: Int,
        val bannerId: Int,
        val labelId: Int,
    )
}
