package net.mullvad.mullvadvpn.lib.repository

import arrow.core.Either
import java.io.ByteArrayInputStream
import java.io.IOException
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.lib.model.HomeImportError
import net.mullvad.mullvadvpn.lib.model.MAX_HOME_IMPORT_BYTES
import org.junit.jupiter.api.Test

class HomeImportRepositoryTest {
    private val reader = HomeImportInputReader(Dispatchers.IO)

    @Test
    fun `ensure document and paste pass the same UTF-8 bytes without stripping BOM or CRLF`() =
        runTest {
            val text = "\uFEFF[Interface]\r\n# caf\u00e9"
            val expected = text.encodeToByteArray()
            val stream = TrackingStream(expected)
            val document =
                reader.fromDocument({ stream }) {
                    assertTrue(stream.closed)
                    assertContentEquals(expected, it.bytes)
                    Either.Left(HomeImportError.InvalidInput)
                }
            val paste =
                reader.fromPaste(text) {
                    assertContentEquals(expected, it.bytes)
                    Either.Left(HomeImportError.InvalidInput)
                }
            assertEquals(Either.Left(HomeImportError.InvalidInput), document)
            assertEquals(document, paste)
        }

    @Test
    fun `ensure document reads at most one byte beyond the limit and closes`() = runTest {
        val stream = TrackingStream(ByteArray(MAX_HOME_IMPORT_BYTES + 100))
        assertEquals(
            Either.Left(HomeImportError.InputTooLarge),
            reader.fromDocument({ stream }) { error("Must not preview") },
        )
        assertEquals(MAX_HOME_IMPORT_BYTES + 1, stream.bytesRead)
        assertTrue(stream.closed)
    }

    @Test
    fun `ensure document allows the exact limit and clears owned bytes after preview`() = runTest {
        val stream = TrackingStream(ByteArray(MAX_HOME_IMPORT_BYTES) { 1 })
        var used = byteArrayOf()
        reader.fromDocument({ stream }) {
            used = it.bytes
            assertTrue(used.all { byte -> byte == 1.toByte() })
            Either.Left(HomeImportError.InvalidInput)
        }
        assertEquals(MAX_HOME_IMPORT_BYTES, used.size)
        assertTrue(used.all { it == 0.toByte() })
        assertTrue(stream.closed)
    }

    @Test
    fun `ensure paste limits encoded bytes and document failures are safe values`() = runTest {
        assertEquals(
            Either.Left(HomeImportError.InputTooLarge),
            reader.fromPaste("\u00e9".repeat(MAX_HOME_IMPORT_BYTES)) { error("Must not preview") },
        )
        val stream =
            object : TrackingStream(byteArrayOf()) {
                override fun read(b: ByteArray, off: Int, len: Int): Int =
                    throw IOException("source-canary")
            }
        assertEquals(
            Either.Left(HomeImportError.DocumentUnreadable),
            reader.fromDocument({ stream }) { error("Must not preview") },
        )
        assertTrue(stream.closed)
    }

    private open class TrackingStream(bytes: ByteArray) : ByteArrayInputStream(bytes) {
        var closed = false
        val bytesRead: Int
            get() = pos

        override fun close() {
            closed = true
            super.close()
        }
    }
}
