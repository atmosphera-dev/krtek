package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import androidx.core.database.sqlite.transaction
import kotlinx.coroutines.sync.Mutex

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

    fun list(): List<DecoyNote> =
        readableDatabase
            .rawQuery("SELECT * FROM notes ORDER BY updated_at DESC, id DESC", null)
            .use { cursor ->
                buildList { while (cursor.moveToNext()) add(cursor.note()) }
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

    fun delete(id: Long) {
        writableDatabase.delete("notes", "id = ?", arrayOf(id.toString()))
    }

    private fun SQLiteDatabase.clearActive() {
        update("notes", activeValues(0), "active = 1", null)
    }

    private fun activeValues(value: Int) = ContentValues().apply { put("active", value) }

    private fun Cursor.note() =
        DecoyNote(
            id = getLong(getColumnIndexOrThrow("id")),
            text = getString(getColumnIndexOrThrow("text")),
            active = getInt(getColumnIndexOrThrow("active")) == 1,
            updatedAt = getLong(getColumnIndexOrThrow("updated_at")),
        )
}
