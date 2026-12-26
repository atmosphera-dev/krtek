package net.mullvad.mullvadvpn.lib.grpc

import arrow.core.left
import java.io.IOException
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import mullvad_daemon.management_interface.HomeImportConfirm
import mullvad_daemon.management_interface.HomeImportPreview as WireHomeImportPreview
import mullvad_daemon.management_interface.HomeImportRefusal
import mullvad_daemon.management_interface.HomeImportRequest
import mullvad_daemon.management_interface.HomeImportResult
import net.mullvad.mullvadvpn.lib.model.HomeDnsResolver
import net.mullvad.mullvadvpn.lib.model.HomeImportConfirmation
import net.mullvad.mullvadvpn.lib.model.HomeImportDraft
import net.mullvad.mullvadvpn.lib.model.HomeImportError
import net.mullvad.mullvadvpn.lib.model.HomeImportSource
import net.mullvad.mullvadvpn.lib.model.SplitDnsPathMode
import net.mullvad.mullvadvpn.lib.model.SplitDnsPolicy
import org.junit.jupiter.api.Test

class HomeImportGrpcTest {
    @Test
    fun `ensure generated configuration request and branch redact private key`() {
        val privateKey = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE="
        val text = "[Interface]\nPrivateKey = $privateKey\n"
        val configuration = HomeImportSource.Configuration(text.encodeToByteArray())
        val request = configuration.toHomeImportRequest().roundTrip()
        val source = assertIs<HomeImportRequest.Source.Configuration>(request.source)
        assertTrue(source.value.utf8.utf8() == text, "Configuration did not survive the wire")

        val otherText = text.replace(privateKey, privateKey.reversed())
        val other =
            HomeImportSource.Configuration(otherText.encodeToByteArray()).toHomeImportRequest()
        val otherSource = assertIs<HomeImportRequest.Source.Configuration>(other.source)
        assertRedacted(request.toString(), other.toString(), privateKey)
        assertRedacted(source.toString(), otherSource.toString(), privateKey)
        assertRedacted(source.value.toString(), otherSource.value.toString(), privateKey)
    }

    @Test
    fun `ensure generated manual request and branch redact source values`() {
        val manual =
            HomeImportSource.Manual(
                    HomeImportSource.Manual.Local(
                        "private-canary",
                        "address-canary",
                        "dns-canary",
                        "mtu-canary",
                    ),
                    HomeImportSource.Manual.Peer(
                        "public-canary",
                        "allowed-canary",
                        "endpoint-canary",
                        "psk-canary",
                        "keepalive-canary",
                    ),
                )
                .toHomeImportRequest()
                .roundTrip()
        val source = assertIs<HomeImportRequest.Source.Manual>(manual.source)
        assertTrue(source.value.private_key == "private-canary", "Private key did not round-trip")
        assertTrue(source.value.preshared_key == "psk-canary", "PSK did not round-trip")
        assertFalse("-canary" in manual.toString())
        assertFalse("-canary" in source.toString())
        assertFalse("-canary" in source.value.toString())
    }

    @Test
    fun `ensure confirmation preserves absent and explicitly empty edits`() {
        val draft = HomeImportDraft("opaque-canary")
        val preserve = HomeImportConfirmation(draft).toHomeImportConfirm().roundTrip()
        val clear = HomeImportConfirmation(draft, emptyList()).toHomeImportConfirm().roundTrip()
        val edit =
            HomeImportConfirmation(draft, listOf("route-canary")).toHomeImportConfirm().roundTrip()
        assertNull(preserve.routes)
        assertNull(preserve.split_dns)
        assertEquals(emptyList(), assertNotNull(clear.routes).prefixes)
        assertEquals(listOf("route-canary"), edit.routes?.prefixes)
        assertEquals(draft.id, preserve.draft?.id)
        assertFalse("-canary" in edit.toString())
        assertFalse("-canary" in draft.toWireDraft().toString())
    }

    @Test
    fun `ensure inline DNS and draft travel together without exposing resolver or suffix`() {
        val draft = HomeImportDraft("opaque-canary")
        val policy =
            SplitDnsPolicy(
                enabled = true,
                suffixes = listOf("private-canary.home."),
                homeResolver = HomeDnsResolver.parse("192.168.99.1"),
                pathMode = SplitDnsPathMode.Tunnel,
            )
        val wire =
            HomeImportConfirmation(draft, splitDns = policy).toHomeImportConfirm().roundTrip()
        assertEquals(draft.id, wire.draft?.id)
        assertEquals(policy.suffixes, wire.split_dns?.suffixes)
        assertEquals("192.168.99.1", wire.split_dns?.home_resolver)
        assertFalse("192.168.99.1" in wire.toString())
        assertFalse("private-canary" in wire.toString())
    }

    @Test
    fun `ensure preview separates routed prefixes from peer allowed prefixes`() {
        val draft = HomeImportDraft("opaque-canary")
        val preview =
            WireHomeImportPreview(
                    draft = draft.toWireDraft(),
                    routed_prefixes = listOf("192.0.2.0/24"),
                    peer_allowed_ips = listOf("0.0.0.0/0"),
                    endpoint_host = "example.test",
                    endpoint_port = 51820,
                    dns_search = listOf("home.example"),
                    ignored =
                        listOf(WireHomeImportPreview.IgnoredDirective("Interface", "PostUp", 5)),
                )
                .toHomeImportPreview()
        assertEquals(draft, preview.draft)
        assertEquals(listOf("192.0.2.0/24"), preview.routedPrefixes)
        assertEquals(listOf("0.0.0.0/0"), preview.peer.allowedIps)
        assertEquals(listOf("home.example"), preview.network.dnsSearch)
        assertEquals("PostUp", preview.ignored.single().key)
        assertNull(preview.peer.persistentKeepalive)
        assertNull(preview.network.mtu)
        assertEquals(HomeImportError.Unexpected, IOException("private-canary").toHomeImportError())
    }

    @Test
    fun `ensure each refusal reason has its own error`() {
        val errors =
            HomeImportRefusal.Reason.entries.associateWith {
                HomeImportRefusal(reason = it, field = "MTU").toHomeImportError()
            }
        assertEquals(
            mapOf(
                HomeImportRefusal.Reason.UNRECOGNIZED to HomeImportError.InvalidInput,
                HomeImportRefusal.Reason.TOO_LARGE to HomeImportError.InputTooLarge,
                HomeImportRefusal.Reason.DAMAGED to HomeImportError.LinkDamaged,
                HomeImportRefusal.Reason.NEWER_FORMAT to HomeImportError.LinkFormatTooNew,
                HomeImportRefusal.Reason.SUBSCRIPTION to HomeImportError.SubscriptionLink,
                HomeImportRefusal.Reason.ADMIN_LINK to HomeImportError.AdminLink,
                HomeImportRefusal.Reason.OTHER_PROTOCOL to HomeImportError.UnsupportedProtocol,
                HomeImportRefusal.Reason.AMBIGUOUS to HomeImportError.SeveralConnections,
                HomeImportRefusal.Reason.INCOMPLETE to HomeImportError.NoClientConfiguration,
                HomeImportRefusal.Reason.INVALID_FIELD to HomeImportError.InvalidSetting("MTU"),
            ),
            errors,
        )
    }

    @Test
    fun `ensure an unknown reason and a missing setting name give the general error`() {
        // Field 2 of the result, holding a refusal with reason 99.
        val unknown = byteArrayOf(0x12, 2, 0x08, 99)
        assertEquals(
            HomeImportError.InvalidInput.left(),
            HomeImportResult.ADAPTER.decode(unknown).toHomeImportResult(),
        )
        val unnamed = HomeImportRefusal(reason = HomeImportRefusal.Reason.INVALID_FIELD)
        assertEquals(HomeImportError.InvalidInput, unnamed.toHomeImportError())
    }

    @Test
    fun `ensure the preview names the protocol of the tunnel`() {
        for (amneziaWg in listOf(true, false)) {
            val wire =
                WireHomeImportPreview(
                    draft = HomeImportDraft("draft").toWireDraft(),
                    amnezia_wg = amneziaWg,
                )
            val received = WireHomeImportPreview.ADAPTER.decode(wire.encode())
            assertEquals(amneziaWg, received.toHomeImportPreview().amneziaWg)
        }
    }

    @Test
    fun `ensure an answer without a result is unexpected`() {
        assertEquals(HomeImportError.Unexpected.left(), HomeImportResult().toHomeImportResult())
    }

    private fun assertRedacted(rendering: String, otherRendering: String, privateKey: String) {
        assertTrue(
            privateKey !in rendering && rendering == otherRendering,
            "Generated debug output exposed configuration",
        )
    }

    private fun HomeImportRequest.roundTrip() =
        HomeImportRequest.ADAPTER.decode(HomeImportRequest.ADAPTER.encode(this))

    private fun HomeImportConfirm.roundTrip() =
        HomeImportConfirm.ADAPTER.decode(HomeImportConfirm.ADAPTER.encode(this))
}
