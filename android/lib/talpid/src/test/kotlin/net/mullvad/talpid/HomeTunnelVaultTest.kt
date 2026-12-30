package net.mullvad.talpid

import java.io.File
import java.util.Base64
import javax.crypto.AEADBadTagException
import javax.crypto.spec.SecretKeySpec
import org.junit.jupiter.api.Assertions.assertArrayEquals
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertThrows
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir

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
    fun `ensure only complete keys have a reference and it leads back to their file`() {
        val profile = "00000000-0000-0000-0000-00000000000a"
        val secret = "00000000-0000-0000-0000-00000000000b"
        val name = HomeTunnelFiles.name("$profile/$secret")
        assertEquals("$profile/$secret", HomeTunnelFiles.reference(name))
        for (other in
            listOf(
                "",
                "pending-1234.sealed",
                "$profile-$secret",
                "$profile/$secret.sealed",
                "$profile-$secret.sealed.sealed",
                "$profile-${secret.uppercase()}.sealed",
            )) {
            assertNull(HomeTunnelFiles.reference(other), other)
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

    @Test
    fun `ensure a file sealed before AmneziaWG support still opens`(@TempDir directory: File) {
        // Written by the version before it, with this key and a preshared key of twos.
        val file = File(directory, "old.sealed")
        file.writeBytes(Base64.getDecoder().decode(SEALED_BEFORE_AMNEZIA))
        val expected = byteArrayOf(1) + ByteArray(32) { 1 } + ByteArray(32) { 2 }
        val sealed = HomeTunnelEnvelope.read(file)
        assertArrayEquals(expected, HomeTunnelEnvelope.open(key, "profile-a/secret-a", sealed))
    }

    @Test
    fun `ensure both credential sizes survive a file and all others are refused`(
        @TempDir directory: File
    ) {
        val reference = "profile-a/secret-a"
        val file = File(directory, "entry.sealed")
        for (size in listOf(65, 97)) {
            val credentials = ByteArray(size) { it.toByte() }
            file.writeBytes(HomeTunnelEnvelope.seal(key, reference, credentials))
            val opened = HomeTunnelEnvelope.open(key, reference, HomeTunnelEnvelope.read(file))
            assertArrayEquals(credentials, opened)
        }
        for (size in listOf(0, 64, 66, 96, 98)) {
            assertThrows(IllegalArgumentException::class.java) {
                HomeTunnelEnvelope.seal(key, reference, ByteArray(size))
            }
            val sealed = ByteArray(size + 28)
            assertThrows(IllegalArgumentException::class.java) {
                HomeTunnelEnvelope.open(key, reference, sealed)
            }
            file.writeBytes(sealed)
            assertThrows(IllegalArgumentException::class.java) { HomeTunnelEnvelope.read(file) }
        }
    }

    private companion object {
        const val SEALED_BEFORE_AMNEZIA =
            "MKUU07DjZzgcu5TVM5wWjG30Ico8cHpuYGLmb08xUyuZ6Wdo40ZnzVZ3e8IccLaH" +
                "szV5SUNETZK9s+i8/rswO7mCUGBU4UI3KztKAoGiAdgHyNvgZT/GrWIQ5OCL"
    }
}
