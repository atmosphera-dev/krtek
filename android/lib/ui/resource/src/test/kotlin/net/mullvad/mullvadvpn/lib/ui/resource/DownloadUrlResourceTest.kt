package net.mullvad.mullvadvpn.lib.ui.resource

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test

class DownloadUrlResourceTest {
    @Test
    fun `sideloaded updates should point to Krtek releases`() {
        assertEquals(
            "https://github.com/atmosphera-dev/krtek/releases",
            stringResourceElement("strings_non_translatable.xml", "download_url").textContent,
        )
    }
}
