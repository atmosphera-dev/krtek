package net.mullvad.mullvadvpn.talpid

import androidx.test.platform.app.InstrumentationRegistry
import java.util.UUID
import net.mullvad.mullvadvpn.feature.appicon.impl.decoy.NotesDatabase
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertThrows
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
}
