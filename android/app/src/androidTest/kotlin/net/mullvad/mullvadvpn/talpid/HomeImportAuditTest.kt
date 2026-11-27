package net.mullvad.mullvadvpn.talpid

import android.content.Context
import android.util.Base64
import java.io.File
import java.security.MessageDigest
import java.time.Instant
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.talpid.HomeTunnelVault
import org.json.JSONArray
import org.json.JSONObject

internal class HomeImportConfigTest(val text: String) {
    private val fields =
        text
            .lineSequence()
            .filter { '=' in it }
            .associate {
                it.substringBefore('=').trim() to it.substringAfter('=').trim()
            }
    private val privateKey = key("PrivateKey")
    private val presharedKey = key("PresharedKey")
    private val publicKey = key("PublicKey")
    private val canaries = listOf(value("PrivateKey"), value("PresharedKey"))

    val address = value("Address")
    val endpoint = value("Endpoint")
    val route = value("AllowedIPs")
    val dns = value("DNS")

    init {
        check(privateKey.size == 32 && presharedKey.size == 32 && publicKey.size == 32)
        check(!privateKey.contentEquals(presharedKey))
        check(!privateKey.contentEquals(publicKey) && !presharedKey.contentEquals(publicKey))
    }

    fun manualFields() =
        linkedMapOf(
            "Private key" to value("PrivateKey"),
            "Tunnel addresses" to address,
            "DNS (optional)" to dns,
            "MTU (optional)" to value("MTU"),
            "Peer public key" to value("PublicKey"),
            "Preshared key (optional)" to value("PresharedKey"),
            "Allowed IPs" to route,
            "Peer endpoint" to endpoint,
            "Persistent keepalive (optional)" to value("PersistentKeepalive"),
        )

    fun checkUiText(text: CharSequence?) {
        check(text == null || canaries.none { text.contains(it.trimEnd('=')) }) {
            "Credential appeared in rendered Home UI"
        }
    }

    fun checkProfile(profile: HomeTunnel) {
        val peer = profile.peer
        check(peer.publicKey == publicKey.toList()) {
            "Settings returned a different peer public key"
        }
        check("${peer.endpointHost}:${peer.endpointPort}" == endpoint)
        check(peer.allowedIps == listOf(route) && profile.routedPrefixes == listOf(route))
        check(peer.persistentKeepalive == value("PersistentKeepalive").toIntOrNull())
        check(
            profile.network ==
                HomeTunnel.Network(listOf(address), value("MTU").toIntOrNull(), listOf(dns))
        )
    }

    fun checkEnvelope(ciphertext: ByteArray, read: () -> ByteArray) {
        val expected = byteArrayOf(1) + privateKey + presharedKey
        try {
            // Check the raw and encoded canaries, not just the envelope length or its filename.
            val representations =
                listOf(privateKey, presharedKey) + canaries.map { it.encodeToByteArray() }
            check(representations.none { ciphertext.containsBytes(it) }) {
                "Vault contains plaintext"
            }
            val actual = read()
            try {
                check(MessageDigest.isEqual(expected, actual)) {
                    "Vault did not authenticate the imported keys"
                }
            } finally {
                actual.fill(0)
            }
        } finally {
            expected.fill(0)
        }
    }

    private fun key(name: String) = Base64.decode(value(name), Base64.DEFAULT)

    private fun value(name: String) =
        checkNotNull(fields[name]) { "Missing import fixture field: $name" }

    private fun ByteArray.containsBytes(needle: ByteArray) =
        (0..size - needle.size).any { offset ->
            needle.indices.all { this[offset + it] == needle[it] }
        }
}

internal class HomeImportAuditTest(private val target: Context, private val token: String) {
    val config =
        File(target.cacheDir, "krtek-import/$token.conf").let {
            check(it.isFile && it.length() in 1..4096) { "Stage the private WireGuard fixture" }
            HomeImportConfigTest(it.readText())
        }
    private val vaultRoot = File(target.noBackupFilesDir, "home-tunnel-v1")

    fun vaultEntries(): Set<String> = vaultRoot.list().orEmpty().toSet()

    fun verifySaved(profile: HomeTunnel): String {
        config.checkProfile(profile)
        val envelope = File(vaultRoot, "${profile.id}-${profile.secretRef}.sealed")
        check(envelope.isFile && envelope.length() == 93L) { "Missing sealed no-backup entry" }
        val bytes = envelope.readBytes()
        config.checkEnvelope(bytes) {
            HomeTunnelVault(target.noBackupFilesDir).read("${profile.id}/${profile.secretRef}")
        }
        val publicRecord =
            JSONArray()
                .put(profile.id)
                .put(profile.secretRef)
                .put(profile.enabled)
                .put(profile.peer.endpointHost)
                .put(profile.peer.endpointPort)
                .put(profile.peer.persistentKeepalive)
                .put(JSONArray(profile.peer.publicKey))
                .put(JSONArray(profile.peer.allowedIps))
                .put(JSONArray(profile.routedPrefixes))
                .put(JSONArray(profile.network.addresses))
                .put(profile.network.mtu)
                .put(JSONArray(profile.network.dnsServers))
                .toString()
        val digest = MessageDigest.getInstance("SHA-256")
        digest.update(publicRecord.encodeToByteArray())
        return Base64.encodeToString(digest.digest(bytes), Base64.NO_WRAP)
    }

    fun saveCheckpoint(digest: String, handshake: Instant) {
        val file = checkpoint(token)
        check(!file.exists())
        file.writeText(
            JSONObject().put("digest", digest).put("handshake", handshake.toString()).toString()
        )
    }

    fun oldHandshake(previousToken: String, digest: String): Instant {
        val record = JSONObject(checkpoint(previousToken).readText())
        check(record.getString("digest") == digest) {
            "Saved profile or ciphertext changed after restart"
        }
        return Instant.parse(record.getString("handshake"))
    }

    private fun checkpoint(challenge: String) =
        File(target.filesDir, "krtek-probes/home-$challenge/import-checkpoint.json")
}
