package net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation

import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import net.mullvad.mullvadvpn.lib.ui.resource.R
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test
import org.w3c.dom.Element

class AppObfuscationTest {
    @Test
    fun `each icon choice should have distinct resources and a stable alias`() {
        val entries = AppObfuscation.entries
        assertEquals(6, entries.size)
        assertEquals(entries.size, entries.map { it.className }.toSet().size)
        assertEquals(entries.size, entries.map { it.iconId }.toSet().size)
        assertEquals(entries.size, entries.map { it.bannerId }.toSet().size)
        assertEquals(entries.size, entries.map { it.labelId }.toSet().size)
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
