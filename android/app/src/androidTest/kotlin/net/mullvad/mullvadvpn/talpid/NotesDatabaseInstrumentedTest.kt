package net.mullvad.mullvadvpn.talpid

import androidx.test.platform.app.InstrumentationRegistry
import java.util.UUID
import net.mullvad.mullvadvpn.feature.appicon.impl.decoy.DecoyNote
import net.mullvad.mullvadvpn.feature.appicon.impl.decoy.NotesDatabase
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertThrows
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class NotesDatabaseInstrumentedTest {
    @Test
    fun notesRetainOnlyOneActiveRowAndPersistTextAcrossReopen() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val name = "decoy-notes-test-${UUID.randomUUID()}.db"
        try {
            val edited =
                NotesDatabase(context, name).use { database ->
                    val first = database.create(1)
                    val second = database.create(2)
                    assertEquals(listOf(second), database.list().filter { it.active }.map { it.id })
                    database.save(first, "Retained text", 3)
                    database.activate(first)
                    assertThrows(IllegalStateException::class.java) { database.activate(-1) }
                    assertEquals(listOf(first), database.list().filter { it.active }.map { it.id })
                    first
                }
            NotesDatabase(context, name).use { database ->
                val notes = database.list()
                assertEquals(edited, notes.first().id)
                assertEquals("Retained text", notes.first().text)
                assertEquals(edited, notes.single { it.active }.id)
                database.closeNote(edited)
                assertEquals(emptyList<Any>(), database.list().filter { it.active })
                database.delete(edited)
                assertEquals(1, database.list().size)
            }
        } finally {
            context.deleteDatabase(name)
        }
    }

    @Test
    fun oversizedNoteRetainsMultibyteTextAndNulAcrossReopen() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val name = "decoy-notes-test-${UUID.randomUUID()}.db"
        // 2,200,003 UTF-8 bytes, with embedded NULs and characters of all four byte widths.
        val text = "a\u00e9\u6f22\uD83D\uDE00\u0000".repeat(200_000) + "end"
        try {
            val (largeId, smallId) =
                NotesDatabase(context, name).use { database ->
                    val large = database.create(1)
                    val small = database.create(2)
                    database.save(large, text, 3)
                    database.save(small, "Neighbor", 4)
                    large to small
                }
            NotesDatabase(context, name).use { database ->
                val neighbor = DecoyNote(smallId, "Neighbor", active = true, updatedAt = 4)
                val notes = database.list()
                assertEquals(listOf(smallId, largeId), notes.map { it.id })
                assertEquals(neighbor, notes.first())
                val large = notes.last()
                // Keep a failed assertion from dumping a multi-megabyte note to logcat.
                assertEquals(text.length, large.text.length)
                assertTrue(text == large.text, "Oversized note text changed after reopening")
                database.delete(largeId)
                assertEquals(listOf(neighbor), database.list())
            }
        } finally {
            context.deleteDatabase(name)
        }
    }
}
