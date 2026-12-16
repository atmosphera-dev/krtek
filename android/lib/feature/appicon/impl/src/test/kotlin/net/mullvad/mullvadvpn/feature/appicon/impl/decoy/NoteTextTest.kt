package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import java.io.ByteArrayOutputStream
import java.util.zip.ZipInputStream
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Test

class NoteTextTest {
    @Test
    fun `opening should choose the active note or the list`() {
        val note = DecoyNote(1, "Plans", false, 10)
        assertNull(activeNote(listOf(note)))
        assertNull(activeNote(emptyList()))
        val active = note.copy(id = 2, active = true)
        assertEquals(active, activeNote(listOf(note, active)))
    }

    @Test
    fun `preview should show the first nonempty lines`() {
        assertEquals(
            NotePreview("Shopping", "Bring fruit"),
            notePreview("\n Shopping \n \n Bring fruit \nother"),
        )
        assertEquals(NotePreview("Title", null), notePreview("Title\n"))
        assertEquals(NotePreview(null, null), notePreview(" \n  "))
    }

    @Test
    fun `archive should contain distinct safe filenames and exact text`() {
        val samples =
            listOf(
                DecoyNote(1, "Fish & chips\nBring tea", false, 2),
                DecoyNote(2, "Fish & chips\nExact\n", true, 1),
            )
        val bytes = ByteArrayOutputStream().also { writeNotesArchive(it, samples) }
        ZipInputStream(bytes.toByteArray().inputStream()).use { archive ->
            assertEquals("001-fish-chips.txt", archive.nextEntry.name)
            assertEquals(samples[0].text, archive.readBytes().decodeToString())
            assertEquals("002-fish-chips.txt", archive.nextEntry.name)
            assertEquals(samples[1].text, archive.readBytes().decodeToString())
            assertNull(archive.nextEntry)
        }
        assertEquals("note-4.txt", noteExportName(DecoyNote(4, "/..", false, 0)))
    }
}
