package net.mullvad.talpid

import javax.crypto.AEADBadTagException
import javax.crypto.spec.SecretKeySpec
import org.junit.jupiter.api.Assertions.assertArrayEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertThrows
import org.junit.jupiter.api.Test

class HomeTunnelVaultTest {
    private val key = SecretKeySpec(ByteArray(32) { 1 }, "AES")
    private val canary = ByteArray(65) { 2 }

    @Test
    fun `ensure ciphertext round trips without plaintext and is bound to exact reference`() {
        val sealed = HomeTunnelEnvelope.seal(key, "profile-a/secret-a", canary)
        assertArrayEquals(canary, HomeTunnelEnvelope.open(key, "profile-a/secret-a", sealed))
        assertFalse(sealed.asList().windowed(canary.size).contains(canary.asList()))
        assertThrows(AEADBadTagException::class.java) {
            HomeTunnelEnvelope.open(key, "profile-a/secret-b", sealed)
        }
        assertThrows(AEADBadTagException::class.java) {
            HomeTunnelEnvelope.open(key, "profile-b/secret-a", sealed)
        }
    }

    @Test
    fun `ensure modified ciphertext and an unavailable key cannot return credentials`() {
        val reference = "profile-a/secret-a"
        val sealed = HomeTunnelEnvelope.seal(key, reference, canary)
        val differentKey = SecretKeySpec(ByteArray(32) { 3 }, "AES")
        assertThrows(AEADBadTagException::class.java) {
            HomeTunnelEnvelope.open(differentKey, reference, sealed)
        }
        sealed[sealed.lastIndex] = (sealed.last().toInt() xor 1).toByte()
        assertThrows(AEADBadTagException::class.java) {
            HomeTunnelEnvelope.open(key, reference, sealed)
        }
    }
}
