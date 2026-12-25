package net.mullvad.mullvadvpn.app

import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import net.mullvad.mullvadvpn.lib.ui.resource.R
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.w3c.dom.Element

/**
 * The system draws the splash from the manifest before any app code runs. These tests follow the
 * same path as the system: launcher alias, target activity, theme, splash icon.
 */
class AppIdentitySplashTest {
    private val aliases =
        elements(File("../lib/feature/appicon/impl/src/main/AndroidManifest.xml"), "activity-alias")
    private val activities = elements(File("src/main/AndroidManifest.xml"), "activity")
    private val styles =
        File("../lib/ui/resource/src/main")
            .walk()
            .filter { it.extension == "xml" && it.parentFile?.name.orEmpty().startsWith("values") }
            .flatMap { elements(it, "style") }
            .toList()

    @Test
    fun `each identity should start with a splash showing its own icon`() {
        AppObfuscation.entries.forEach { identity ->
            val alias = alias(identity)
            val theme = activity(identity).attribute("theme").removePrefix("@style/")

            assertEquals(styleId(theme), identity.splashThemeId, identity.name)
            // Exactly one definition, so that no API level or night mode shows something else
            val style = styles.single { it.getAttribute("name") == theme }
            assertEquals(
                listOf(alias.attribute("icon")),
                style.items("windowSplashScreenAnimatedIcon"),
                identity.name,
            )
        }
    }

    @Test
    fun `no identity should share its start activity or splash`() {
        val entries = AppObfuscation.entries
        assertEquals(entries.size, entries.map { activityName(it) }.toSet().size)
        assertEquals(entries.size, entries.map { it.splashThemeId }.toSet().size)
    }

    @Test
    fun `the shared splash theme should not carry any identity`() {
        val shared = styles.single { it.getAttribute("name") == "Theme.App.Starting" }
        assertEquals(emptyList<String>(), shared.items("windowSplashScreenAnimatedIcon"))
        assertEquals(
            listOf("@color/icon_background"),
            shared.items("windowSplashScreenBackground"),
        )
    }

    @Test
    fun `each start activity should present the identity and otherwise match MainActivity`() {
        val main = activities.single { it.attribute("name") == MainActivity::class.java.name }
        AppObfuscation.entries.forEach { identity ->
            val alias = alias(identity)
            val activity = activity(identity)
            assertTrue(
                MainActivity::class.java.isAssignableFrom(Class.forName(activityName(identity))),
                identity.name,
            )
            listOf("icon", "banner").forEach {
                assertEquals(alias.attribute(it), activity.attribute(it), "${identity.name} $it")
            }
            // Without its own label an activity has the one of the application
            val label = activity.attribute("label").ifEmpty { "@string/app_name" }
            assertEquals(alias.attribute("label"), label, identity.name)
            listOf(
                    "enableOnBackInvokedCallback",
                    "launchMode",
                    "screenOrientation",
                    "windowSoftInputMode",
                    "enabled",
                    "exported",
                )
                .forEach {
                    assertEquals(main.attribute(it), activity.attribute(it), "${identity.name} $it")
                }
        }
    }

    private fun alias(identity: AppObfuscation) =
        aliases.single { it.attribute("name") == identity.className }

    private fun activityName(identity: AppObfuscation) =
        alias(identity).attribute("targetActivity")

    private fun activity(identity: AppObfuscation) =
        activities.single { it.attribute("name") == activityName(identity) }

    private fun styleId(name: String) =
        R.style::class.java.getField(name.replace('.', '_')).getInt(null)

    private fun Element.attribute(name: String) = getAttribute("android:$name")

    private fun Element.items(name: String) =
        getElementsByTagName("item").let { items ->
            (0 until items.length)
                .map { items.item(it) as Element }
                .filter { it.getAttribute("name").removePrefix("android:") == name }
                .map { it.textContent.trim() }
        }

    private fun elements(file: File, tag: String): List<Element> {
        val nodes =
            DocumentBuilderFactory.newInstance()
                .newDocumentBuilder()
                .parse(file)
                .getElementsByTagName(tag)
        return (0 until nodes.length).map { nodes.item(it) as Element }
    }
}
