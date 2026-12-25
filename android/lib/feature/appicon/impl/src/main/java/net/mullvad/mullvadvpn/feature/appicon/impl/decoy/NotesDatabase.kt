package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import androidx.core.database.sqlite.transaction
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

private const val TEXT_CHUNK_BYTES = 256 * 1024

data class DecoyNote(val id: Long, val text: String, val active: Boolean, val updatedAt: Long)

class NotesDatabase(context: Context, name: String = "decoy_notes.db") :
    SQLiteOpenHelper(context, name, null, 1) {
    internal val operations = Mutex()

    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL(
            """
            CREATE TABLE notes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                text TEXT NOT NULL,
                active INTEGER NOT NULL DEFAULT 0 CHECK(active IN (0, 1)),
                updated_at INTEGER NOT NULL
            )
            """
                .trimIndent()
        )
        db.execSQL("CREATE UNIQUE INDEX one_active_note ON notes(active) WHERE active = 1")
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) {
        error("No migration from $oldVersion to $newVersion")
    }

    fun list(): List<DecoyNote> {
        val database = readableDatabase
        // A read-only fallback cannot start a write transaction. All app writes go through this
        // helper, so a fallback has no writer to race against.
        return if (database.isReadOnly) {
            database.readNotes()
        } else {
            database.transaction(exclusive = false) { readNotes() }
        }
    }

    fun create(now: Long): Long = writableDatabase.transaction {
        clearActive()
        insertOrThrow(
            "notes",
            null,
            ContentValues().apply {
                put("text", "")
                put("active", 1)
                put("updated_at", now)
            },
        )
    }

    fun activate(id: Long) {
        writableDatabase.transaction {
            clearActive()
            check(update("notes", activeValues(1), "id = ?", arrayOf(id.toString())) == 1)
        }
    }

    fun closeNote(id: Long) {
        writableDatabase.update("notes", activeValues(0), "id = ?", arrayOf(id.toString()))
    }

    fun save(id: Long, text: String, now: Long) {
        val values =
            ContentValues().apply {
                put("text", text)
                put("updated_at", now)
            }
        check(writableDatabase.update("notes", values, "id = ?", arrayOf(id.toString())) == 1)
    }

    internal fun flush(id: Long, text: String, now: Long, deactivate: Boolean): List<DecoyNote> =
        writableDatabase.transaction {
            val changed =
                rawQuery(
                        "SELECT CAST(text AS BLOB) != CAST(? AS BLOB) FROM notes WHERE id = ?",
                        arrayOf(text, id.toString()),
                    )
                    .use { cursor ->
                        check(cursor.moveToFirst())
                        cursor.getInt(0) != 0
                    }
            if (changed) save(id, text, now)
            if (deactivate) closeNote(id)
            readNotes()
        }

    fun delete(id: Long) {
        writableDatabase.delete("notes", "id = ?", arrayOf(id.toString()))
    }

    private fun SQLiteDatabase.clearActive() {
        update("notes", activeValues(0), "active = 1", null)
    }

    private fun activeValues(value: Int) = ContentValues().apply { put("active", value) }

    private fun SQLiteDatabase.readNotes(): List<DecoyNote> =
        rawQuery(
                """
                SELECT id, active, updated_at, length(CAST(text AS BLOB)) AS byte_count,
                    CASE WHEN length(CAST(text AS BLOB)) <= CAST(? AS INTEGER)
                         THEN CAST(text AS BLOB) END AS inline_text
                FROM notes ORDER BY updated_at DESC, id DESC
                """
                    .trimIndent(),
                arrayOf(TEXT_CHUNK_BYTES.toString()),
            )
            .use { cursor ->
                val byteCount = cursor.getColumnIndexOrThrow("byte_count")
                val inlineText = cursor.getColumnIndexOrThrow("inline_text")
                buildList {
                    while (cursor.moveToNext()) {
                        val id = cursor.getLong(0)
                        add(
                            DecoyNote(
                                id = id,
                                text =
                                    if (cursor.isNull(inlineText)) {
                                        readText(id, cursor.getInt(byteCount))
                                    } else {
                                        cursor.getBlob(inlineText).decodeToString()
                                    },
                                active = cursor.getInt(1) == 1,
                                updatedAt = cursor.getLong(2),
                            )
                        )
                    }
                }
            }

    private fun SQLiteDatabase.readText(id: Long, size: Int): String {
        // Bound each cursor cell without decoding or truncating any individual slice.
        val bytes = ByteArray(size)
        for (offset in bytes.indices step TEXT_CHUNK_BYTES) {
            val count = minOf(TEXT_CHUNK_BYTES, size - offset)
            rawQuery(
                    "SELECT substr(CAST(text AS BLOB), ?, ?) FROM notes WHERE id = ?",
                    arrayOf((offset + 1).toString(), count.toString(), id.toString()),
                )
                .use { cursor ->
                    check(cursor.moveToFirst())
                    val chunk = cursor.getBlob(0)
                    check(chunk.size == count)
                    chunk.copyInto(bytes, offset)
                }
        }
        return bytes.decodeToString()
    }
}

/** Returns once every note change requested before this call has been written. */
suspend fun NotesDatabase.awaitPendingChanges() = operations.withLock {}
