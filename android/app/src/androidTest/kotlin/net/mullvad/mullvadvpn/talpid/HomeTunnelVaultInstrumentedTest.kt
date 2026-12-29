package net.mullvad.mullvadvpn.talpid

import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.util.UUID
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFails
import net.mullvad.talpid.HomeTunnelVault
import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test

/** The real key store, in a directory of its own. */
class HomeTunnelVaultInstrumentedTest {
    private val directory =
        File(InstrumentationRegistry.getInstrumentation().targetContext.cacheDir, "vault-test")
    private val vault = HomeTunnelVault(directory)
    private val files
        get() = File(directory, "home-tunnel-v1").list().orEmpty().toList()

    @BeforeEach
    fun setUp() {
        directory.deleteRecursively()
        check(directory.mkdir())
    }

    @AfterEach
    fun tearDown() {
        directory.deleteRecursively()
    }

    @Test
    fun onlyUsedKeysShouldBeLeft() {
        vault.deleteAllExcept("")
        assertEquals("", vault.stored())

        val profile = UUID.randomUUID()
        val (replaced, used) = List(2) { "$profile/${UUID.randomUUID()}" }
        val orphan = "${UUID.randomUUID()}/${UUID.randomUUID()}"
        listOf(replaced, used, orphan).forEach { vault.stage(it, key()) }
        // Killed before it had its name.
        File(directory, "home-tunnel-v1/pending-1.sealed").writeBytes(ByteArray(10))
        assertEquals(setOf(replaced, used, orphan), vault.stored().lines().toSet())

        vault.deleteAllExcept(used)

        assertEquals(used, vault.stored())
        assertEquals(1, files.size)
        assertContentEquals(key(), vault.read(used))
        assertFails { vault.read(replaced) }

        // What it can't read as a reference deletes nothing.
        assertFails { vault.deleteAllExcept("something else") }
        assertEquals(1, files.size)

        vault.deleteAllExcept("")
        assertEquals(emptyList(), files)
    }

    private fun key() = ByteArray(65) { 2 }
}
