package net.mullvad.mullvadvpn.feature.lansharing.impl

import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import kotlin.test.assertEquals
import net.mullvad.mullvadvpn.lib.model.HomeImportError
import org.junit.jupiter.api.Test
import org.w3c.dom.Element

class HomeImportMessageTest {
    @Test
    fun `ensure every refused import shows its own text`() {
        val texts =
            mapOf(
                HomeImportError.InvalidInput to "Check your WireGuard configuration and try again.",
                HomeImportError.InvalidSetting("PersistentKeepalive") to
                    "Check PersistentKeepalive in your configuration.",
                HomeImportError.InputTooLarge to "This configuration is too large.",
                HomeImportError.LinkDamaged to "This link is damaged or incomplete. Copy it again.",
                HomeImportError.LinkFormatTooNew to
                    "This link was made by a newer Amnezia version.",
                HomeImportError.SubscriptionLink to
                    "Amnezia Premium and Free keys aren't supported.",
                HomeImportError.AdminLink to
                    "This link gives full access to a server. Share a connection instead.",
                HomeImportError.UnsupportedProtocol to
                    "This link uses a protocol Krtek doesn't support.",
                HomeImportError.SeveralConnections to
                    "This link has several connections. Share just one.",
                HomeImportError.NoClientConfiguration to "This link has no client configuration.",
            )
        assertEquals(texts, texts.mapValues { (error, _) -> error.englishText() })
        assertEquals(texts.size, texts.keys.map { it.message() }.distinct().size)
    }

    /** The text of the English resource file, as Android would show it. */
    private fun HomeImportError.englishText(): String {
        val id = R.string::class.java.fields.single { it.getInt(null) == message() }.name
        val strings =
            DocumentBuilderFactory.newInstance()
                .newDocumentBuilder()
                .parse(File("src/main/res/values/home_tunnel.xml"))
                .getElementsByTagName("string")
        val text =
            (0 until strings.length)
                .map { strings.item(it) as Element }
                .single { it.getAttribute("name") == id }
                .textContent
                .replace(Regex("\\s+"), " ")
                .replace("\\'", "'")
        return if (this is HomeImportError.InvalidSetting) text.format(name) else text
    }
}
