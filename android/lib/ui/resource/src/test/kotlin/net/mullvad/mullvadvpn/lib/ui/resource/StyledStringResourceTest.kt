package net.mullvad.mullvadvpn.lib.ui.resource

import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.params.ParameterizedTest
import org.junit.jupiter.params.provider.CsvSource
import org.w3c.dom.Element

class StyledStringResourceTest {
    @ParameterizedTest
    @CsvSource(
        "appearance_description_warning, Attention:, The app will close automatically",
        "custom_port_recommended_range_first, Attention:, Only some servers support",
        "local_network_sharing_info2, This can impact your anonymity., Avoid enabling this",
        "local_network_sharing_info_block_connections_warning, Attention:, The legacy local-network bypass",
    )
    fun `bold warning keeps a space before the following text`(
        key: String,
        heading: String,
        nextWords: String,
    ) {
        val document =
            DocumentBuilderFactory.newInstance()
                .newDocumentBuilder()
                .parse(File("src/main/res/values/strings.xml"))
        val strings = document.getElementsByTagName("string")
        val resource =
            (0 until strings.length)
                .map { strings.item(it) as Element }
                .single { it.getAttribute("name") == key }
        val bold = resource.firstChild

        assertEquals("b", bold.nodeName)
        assertEquals(heading, bold.textContent)
        assertEquals(" $nextWords", bold.nextSibling.textContent.take(nextWords.length + 1))
    }
}
