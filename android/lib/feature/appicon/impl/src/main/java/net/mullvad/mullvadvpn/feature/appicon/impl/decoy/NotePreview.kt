package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import java.io.OutputStream
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

internal data class NotePreview(val title: String?, val snippet: String?)

internal fun notePreview(text: String): NotePreview {
    val lines = text.lineSequence().map(String::trim).filter(String::isNotEmpty)
    val firstLines = lines.take(2).toList()
    return NotePreview(firstLines.getOrNull(0), firstLines.getOrNull(1))
}

internal fun activeNote(notes: List<DecoyNote>): DecoyNote? = notes.singleOrNull(DecoyNote::active)

internal fun noteExportName(note: DecoyNote): String {
    val slug =
        notePreview(note.text)
            .title
            .orEmpty()
            .lowercase()
            .replace(NonSlug, "-")
            .trim('-')
            .take(MAX_SLUG_LENGTH)
    return if (slug.isBlank()) "note-${note.id}.txt" else "$slug.txt"
}

internal fun writeNotesArchive(output: OutputStream, notes: List<DecoyNote>) {
    ZipOutputStream(output).use { archive ->
        notes.forEachIndexed { i, note ->
            val number = (i + 1).toString().padStart(MIN_ENTRY_NUMBER_LENGTH, '0')
            archive.putNextEntry(ZipEntry("$number-${noteExportName(note)}"))
            archive.write(note.text.encodeToByteArray())
            archive.closeEntry()
        }
    }
}

private val NonSlug = Regex("[^a-z0-9]+")
private const val MAX_SLUG_LENGTH = 48
private const val MIN_ENTRY_NUMBER_LENGTH = 3
