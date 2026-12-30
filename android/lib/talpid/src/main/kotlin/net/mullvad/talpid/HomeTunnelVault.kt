package net.mullvad.talpid

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.system.Os
import android.system.OsConstants
import androidx.annotation.Keep
import java.io.DataInputStream
import java.io.File
import java.io.IOException
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.KeyStore
import java.util.UUID
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Owned by the native daemon. No credential files are included in Android backups. */
@Keep
class HomeTunnelVault(noBackupFilesDir: File) {
    private val root = File(noBackupFilesDir, "home-tunnel-v1")

    @Synchronized
    fun stage(reference: String, credentials: ByteArray) {
        try {
            val entry = entry(reference)
            check(!entry.exists())
            if (root.mkdir()) syncDirectory(checkNotNull(root.parentFile))
            check(root.isDirectory)
            val key = loadKey() ?: createKey()
            val ciphertext = HomeTunnelEnvelope.seal(key, reference, credentials)
            val tmp = Files.createTempFile(root.toPath(), "pending-", ".sealed").toFile()
            try {
                tmp.outputStream().use {
                    it.write(ciphertext)
                    it.fd.sync()
                }
                Files.move(tmp.toPath(), entry.toPath(), StandardCopyOption.ATOMIC_MOVE)
                syncDirectory(root)
            } finally {
                Files.deleteIfExists(tmp.toPath())
            }
        } finally {
            credentials.fill(0)
        }
    }

    @Synchronized
    fun read(reference: String): ByteArray {
        val key = loadKey() ?: throw IOException("Home credential key unavailable")
        return HomeTunnelEnvelope.open(key, reference, HomeTunnelEnvelope.read(entry(reference)))
    }

    @Synchronized
    fun discard(reference: String) {
        Files.deleteIfExists(entry(reference).toPath())
    }

    @Synchronized
    fun retireProfile(profile: String) {
        require(UUID.fromString(profile).toString() == profile)
        if (Files.notExists(root.toPath())) return
        Files.newDirectoryStream(root.toPath(), "$profile-*.sealed").use { entries ->
            entries.forEach { Files.deleteIfExists(it) }
        }
        // Also sync on retries where an earlier unlink succeeded but its sync failed.
        syncDirectory(root)
    }

    /** The references of all stored keys, one per line. */
    @Synchronized
    fun stored(): String =
        files().mapNotNull { HomeTunnelFiles.reference(it.name) }.joinToString("\n")

    /**
     * Durably delete everything but the keys with these references, one per line. Also what is left
     * of keys that were not stored completely.
     */
    @Synchronized
    fun deleteAllExcept(used: String) {
        if (Files.notExists(root.toPath())) return
        val names = used.lines().filter { it.isNotEmpty() }.map(HomeTunnelFiles::name)
        files().filter { it.name !in names }.forEach { Files.deleteIfExists(it.toPath()) }
        // Also after a deletion that could not be synced.
        syncDirectory(root)
    }

    private fun files(): List<File> {
        if (Files.notExists(root.toPath())) return emptyList()
        return root.listFiles()?.toList() ?: throw IOException("Home credentials not listed")
    }

    private fun entry(reference: String) = File(root, HomeTunnelFiles.name(reference))

    private fun loadKey(): SecretKey? =
        KeyStore.getInstance(ANDROID_KEYSTORE).run {
            load(null)
            getKey(KEY_ALIAS, null) as SecretKey?
        }

    private fun createKey(): SecretKey =
        KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE).run {
            init(
                KeyGenParameterSpec.Builder(
                        KEY_ALIAS,
                        KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
                    )
                    .setKeySize(KEY_BITS)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .build()
            )
            generateKey()
        }

    private fun syncDirectory(directory: File) {
        val fd = Os.open(directory.path, OsConstants.O_RDONLY, 0)
        try {
            Os.fsync(fd)
        } finally {
            Os.close(fd)
        }
    }

    private companion object {
        const val ANDROID_KEYSTORE = "AndroidKeyStore"
        const val KEY_ALIAS = "krtek-home-tunnel-v1"
        const val KEY_BITS = 256
    }
}

/** How the file of a key is named after its reference, which is `profile/secret`. */
internal object HomeTunnelFiles {
    private const val SUFFIX = ".sealed"
    private const val ID_LENGTH = 36

    fun name(reference: String): String {
        val parts = reference.split('/')
        require(parts.size == 2 && parts.all { UUID.fromString(it).toString() == it })
        return "${parts[0]}-${parts[1]}$SUFFIX"
    }

    /** `null` for a file that is no complete key. */
    fun reference(name: String): String? {
        val profile = name.take(ID_LENGTH)
        val secret = name.drop(ID_LENGTH + 1).removeSuffix(SUFFIX)
        val reference = "$profile/$secret"
        return reference.takeIf { runCatching { name(it) }.getOrNull() == name }
    }
}

internal object HomeTunnelEnvelope {
    private const val ALGORITHM = "AES/GCM/NoPadding"
    private const val TAG_BITS = 128
    private const val NONCE_SIZE = 12
    private const val PLAIN_SIZE = 65
    private const val AMNEZIA_SIZE = 97
    private const val OVERHEAD = NONCE_SIZE + TAG_BITS / Byte.SIZE_BITS
    private val CREDENTIAL_SIZES = listOf(PLAIN_SIZE, AMNEZIA_SIZE)

    /** Read a sealed file, but only if it has the exact size of one of both forms. */
    fun read(file: File): ByteArray {
        val length = file.length()
        val size = CREDENTIAL_SIZES.map { it + OVERHEAD }.firstOrNull { it.toLong() == length }
        val ciphertext = ByteArray(requireNotNull(size) { "Invalid Home credential size" })
        DataInputStream(file.inputStream()).use {
            it.readFully(ciphertext)
            require(it.read() == -1)
        }
        return ciphertext
    }

    fun seal(key: SecretKey, reference: String, plaintext: ByteArray): ByteArray {
        require(plaintext.size in CREDENTIAL_SIZES)
        val cipher = Cipher.getInstance(ALGORITHM)
        cipher.init(Cipher.ENCRYPT_MODE, key)
        val nonce = cipher.iv
        check(nonce.size == NONCE_SIZE)
        cipher.updateAAD(aad(reference))
        return nonce + cipher.doFinal(plaintext)
    }

    fun open(key: SecretKey, reference: String, ciphertext: ByteArray): ByteArray {
        require(ciphertext.size - OVERHEAD in CREDENTIAL_SIZES)
        val cipher = Cipher.getInstance(ALGORITHM)
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_BITS, ciphertext, 0, NONCE_SIZE))
        cipher.updateAAD(aad(reference))
        return cipher.doFinal(ciphertext, NONCE_SIZE, ciphertext.size - NONCE_SIZE)
    }

    private fun aad(reference: String): ByteArray =
        "krtek/home-tunnel/v1/$reference".encodeToByteArray()
}
