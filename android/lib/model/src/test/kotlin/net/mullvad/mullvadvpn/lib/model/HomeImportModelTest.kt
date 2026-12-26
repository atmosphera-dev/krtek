package net.mullvad.mullvadvpn.lib.model

import kotlin.test.assertFalse
import org.junit.jupiter.api.Test

class HomeImportModelTest {
    @Test
    fun `ensure source and drafts do not display import values`() {
        val privateKey = "private-key-canary"
        val presharedKey = "preshared-key-canary"
        val local = HomeImportSource.Manual.Local(privateKey, "192.0.2.1/32")
        val peer =
            HomeImportSource.Manual.Peer(
                "public-key-canary",
                "0.0.0.0/0",
                "example.test:1",
                presharedKey,
            )
        val draft = HomeImportDraft("draft-token-canary")
        val confirmation = HomeImportConfirmation(draft, listOf("route-canary"))
        val preview =
            HomeImportPreview(
                draft,
                emptyList(),
                HomeImportPreview.Peer(emptyList(), "example.test", 1, null),
                HomeImportPreview.Network(emptyList(), null, emptyList(), emptyList()),
                amneziaWg = false,
                ignored = emptyList(),
            )
        val display =
            listOf(
                    HomeImportSource.Configuration(privateKey.encodeToByteArray()),
                    HomeImportSource.Manual(local, peer),
                    local,
                    peer,
                    draft,
                    confirmation,
                    preview,
                )
                .toString()
        assertFalse("-canary" in display)
    }
}
